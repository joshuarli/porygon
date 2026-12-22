//! Observation and policy trials for pinned Gen 9 Random Battle singles.
#[path = "arena/interval.rs"]
mod interval;
#[path = "arena/simple.rs"]
mod simple;
#[path = "random/follow.rs"]
mod follow;
#[path = "random/play.rs"]
mod play;
#[path = "random/zero.rs"]
mod zero;
#[path = "random/prior.rs"]
mod prior;
#[path = "random/rollout.rs"]
mod rollout;
#[path = "random/select.rs"]
mod select;
#[path = "random/trial.rs"]
mod trial;

use pikapro::{SideId, Team};
use prior::{Bank, Opening, Proposals, Result, generate, generator, opening, roster};
use porygon::{contract::{DONOR_REV, Fnv1a, splitmix64}, shard::hex};
use std::{collections::{BTreeMap, HashSet}, fmt::Write};

const FIRST: u64 = 517734400;
const GAMES: usize = 8192;
const HELP: &str = "random prior
  Score 8192 independent no-preview openings against an empirical lead prior.
  Print a complete per-opening TSV to stdout and the paired report to stderr.
  Example: cargo run --offline --locked --release -p porygon --example random -- prior > prior.tsv

random zero
  Evaluate four frozen OU policies against two fixed opponents without preview.
  Write a TSV of both seats and replay digests to stdout and the paired report to stderr.
  Example: cargo run --offline --locked --release -p porygon --example random -- zero > zero.tsv

random rollout
  Compare lead-number and full-observation samples at the first decision.
  Write one row per player opening to stdout and the paired report to stderr.
  Example: cargo run --offline --locked --release -p porygon --example random -- rollout > rollout.tsv

random responses
  Hold the matched worlds fixed and compare three simulated opponent policies.
  Write one row per player opening to stdout and the paired report to stderr.
  Example: cargo run --offline --locked --release -p porygon --example random -- responses > responses.tsv

random support
  Measure observation matches on the next request after one exchange, without scoring games.
  Example: cargo run --offline --locked --release -p porygon --example random -- support > matches.tsv

random follow
  Pool simulated continuations to change at most one choice after the opening.
  Write both arms to stdout and the paired report to stderr.
  Example: cargo run --offline --locked --release -p porygon --example random -- follow > follow.tsv

random select
  Fit a common opening rule to the frozen responses TSV on stdin and test three fresh rivals.
  Write each opening to stdout and the fitted coefficients and paired report to stderr.
  Example: gzip -dc probes/search/evidence/random/responses.tsv.gz | cargo run --offline --locked --release -p porygon --example random -- select > select.tsv";

#[derive(Clone,Copy,Debug,Eq,Ord,PartialEq,PartialOrd)]
enum Fact {
    Move(pikapro::data::MoveId),
    Tera(u8),
    Reserve(i16),
}

impl Fact {
    fn column(self) -> usize {
        match self { Self::Move(_) => 0, Self::Tera(_) => 1, Self::Reserve(_) => 2 }
    }
}

fn facts(team: &Team, mut add: impl FnMut(Fact)) -> Result<()> {
    let lead = &team.sets[0];
    let dex = pikapro::Format::gen9_random_battle().dex;
    for &id in &lead.moves { add(Fact::Move(id)); }
    add(Fact::Tera(lead.tera_type.ok_or("missing lead tera")? as u8));
    for bench in &team.sets[1..] { add(Fact::Reserve(dex.species(bench.species).num)); }
    Ok(())
}

fn losses(teams: &Proposals<'_>, actual: &Team) -> Result<[[f64;3];2]> {
    if teams.number.is_empty() { return Err("no lead-number support".into()); }
    let mut counts = BTreeMap::<Fact,[u32;3]>::new();
    for (index,rows) in [&teams.number, &teams.matched].into_iter().enumerate() {
        for team in rows {
            facts(team, |key| counts.entry(key).or_default()[index] += 1)?;
        }
    }
    facts(actual, |key| counts.entry(key).or_default()[2] += 1)?;
    let mut totals = [[0.;3];2];
    for (key,[all,same,truth]) in counts {
        let baseline = f64::from(all) / teams.number.len() as f64;
        let conditioned = (f64::from(same) + 16.*baseline) / (teams.matched.len() as f64 + 16.);
        for (row,prob) in totals.iter_mut().zip([baseline, conditioned]) {
            row[key.column()] += (prob - f64::from(truth)).powi(2);
        }
    }
    for row in &mut totals {
        for (x,scale) in row.iter_mut().zip([8.,2.,10.]) { *x /= scale; }
    }
    Ok(totals)
}

fn statistics(label: &str, values: &[[f64;2]]) -> bool {
    let n = values.len() as f64;
    let baseline = values.iter().map(|x| x[0]).sum::<f64>() / n;
    let fitted = values.iter().map(|x| x[1]).sum::<f64>() / n;
    let deltas: Vec<_> = values.iter().map(|[a,b]| a-b).collect();
    let gain = baseline - fitted;
    let se = (deltas.iter().map(|x| (x-gain).powi(2)).sum::<f64>() / (n*(n-1.))).sqrt();
    let evidence = (1..100).map(|k| {
        let fraction = f64::from(k) / 100.;
        deltas.iter().map(|d| (fraction*d).ln_1p()).sum::<f64>().exp()
    }).sum::<f64>() / 99.;
    eprintln!("{label} base={baseline:.9} conditioned={fitted:.9} gain={gain:.9} se={se:.9} evidence={evidence:.6}");
    gain > 0. && evidence > 40.
}

fn score() -> Result<()> {
    let source = generator()?;
    let mut seen = HashSet::new();
    let bank = Bank::build(&source, prior::COUNT, &mut seen)?;
    let mut multiple = 0;
    let mut supported = 0;
    let mut counts = [0;2];
    let mut scores = [Vec::new(),Vec::new(),Vec::new()];
    let mut output = String::from("draw\tseat\tnumber\tmatched\tbase_moves\tmoves\tbase_tera\ttera\tbase_bench\tbench\n");
    for index in 0..GAMES {
        let key = FIRST + index as u64;
        let me = SideId::BOTH[index%2];
        let own = generate(&source, 2*key)?;
        let hidden = generate(&source, 2*key+1)?;
        if !seen.insert(roster(&own)) || !seen.insert(roster(&hidden)) {
            return Err(format!("roster overlap at {key}"));
        }
        let battle = opening(&own, &hidden, me, splitmix64(key ^ 0xc1a48e7dd6b5d331))?;
        let view = Opening::observe(&battle, me)?;
        let candidates = bank.condition(&own, &view)?;
        let n = candidates.number.len();
        let m = candidates.matched.len();
        counts[0] += n;
        counts[1] += m;
        multiple += usize::from(m >= 5);
        supported += usize::from(m > 0);
        let [base,conditioned] = losses(&candidates, &hidden).map_err(|e| format!("{key}: {e}"))?;
        write!(output, "{key}\t{me:?}\t{n}\t{m}").unwrap();
        for j in 0..3 {
            scores[j].push([base[j],conditioned[j]]);
            write!(output, "\t{}\t{}", base[j],conditioned[j]).unwrap();
        }
        output.push('\n');
    }
    let mut id = Fnv1a::new();
    for bytes in [DONOR_REV.as_bytes(), include_bytes!("random.rs").as_slice(), include_bytes!("random/prior.rs"),
                  include_bytes!("../../../Cargo.lock"), output.as_bytes()] {
        id.write(bytes);
    }
    eprintln!("gen9randombattle-opening-1 {} bank={} games={GAMES} rosters={} candidates={counts:?} supported={supported} five={multiple}",
        hex(&id.digest()), prior::COUNT, seen.len());
    let moves = statistics("moves", &scores[0]);
    let tera = statistics("tera", &scores[1]);
    statistics("bench", &scores[2]);
    let passed = 100*supported >= 95*GAMES && 100*multiple >= 90*GAMES && moves && tera;
    print!("{output}");
    eprintln!("passed={passed}");
    if !passed { return Err("opening gate failed".into()); }
    Ok(())
}

fn main() -> Result<()> {
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [mode] if mode == "prior" => score(),
        [mode] if mode == "zero" => zero::run(),
        [mode] if mode == "rollout" => trial::run(rollout::Experiment::Prior),
        [mode] if mode == "responses" => trial::run(rollout::Experiment::Replies),
        [mode] if mode == "support" => follow::support(),
        [mode] if mode == "follow" => follow::run(),
        [mode] if mode == "select" => trial::run(rollout::Experiment::Select(&select::Model::train()?)),
        [] => { println!("{HELP}"); Ok(()) }
        [mode] if matches!(mode.as_str(), "-h" | "--help") => { println!("{HELP}"); Ok(()) }
        _ => Err(HELP.into()),
    }
}

#[test]
fn private_moves_reserves_and_future_chance_cannot_change_the_proposals() {
    let source = generator().unwrap();
    let bank = Bank::build(&source, 256, &mut HashSet::new()).unwrap();
    let own = generate(&source, 521011200).unwrap();
    let foe = generate(&source, prior::BANK).unwrap();
    let mut modified = foe.clone();
    modified.sets.swap(2,3);
    modified.sets[0].moves.swap(0,1);
    for me in SideId::BOTH {
        let a = Opening::observe(&opening(&own, &foe, me, 17).unwrap(), me).unwrap();
        let b = Opening::observe(&opening(&own, &modified, me, 29).unwrap(), me).unwrap();
        assert_eq!(a, b);
        let first = bank.condition(&own, &a).unwrap();
        let second = bank.condition(&own, &b).unwrap();
        assert!(first.matched.contains(&&foe));
        assert_eq!(first.matched, second.matched);
        assert_eq!(first.number, second.number);
    }
}

#[test]
fn no_support_never_substitutes_the_hidden_team() {
    let source = generator().unwrap();
    let team = generate(&source, 521011201).unwrap();
    let blank = Proposals { number: Vec::new(), matched: Vec::new() };
    assert!(losses(&blank, &team).is_err());
    let truth = Proposals { number: vec![&team], matched: vec![&team] };
    assert_eq!(losses(&truth, &team).unwrap(), [[0.;3];2]);
    let other = generate(&source, 521011202).unwrap();
    let miss = Proposals { number: vec![&other], matched: Vec::new() };
    let [a,b] = losses(&miss,&team).unwrap();
    assert_eq!(a,b);
    assert!(a.iter().all(|&x| (0.0..=1.0).contains(&x)));
    let hit = Proposals { number: vec![&other,&team], matched: vec![&team] };
    let [a,b] = losses(&hit,&team).unwrap();
    assert!(b[0] < a[0] && b[2] < a[2]);
}

#[test]
fn rejects_a_preview_and_a_repeated_registration() {
    let source = generator().unwrap();
    let mut seen = HashSet::new();
    Bank::build(&source, 1, &mut seen).unwrap();
    assert!(Bank::build(&source, 1, &mut seen).is_err());
    let factory = porygon::Teams::gen9ou_sets().unwrap();
    let teams = [factory.generate(100).unwrap(),factory.generate(101).unwrap()];
    let battle = pikapro::Battle::new(pikapro::Format::gen9_ou(), teams,
        pikapro::BattleOptions::new(pikapro::Seed::fast(0))).unwrap();
    assert!(Opening::observe(&battle, SideId::P1).is_err());
}
