//! Experimental team selection over validated crossovers of two Sets rosters.
#[path = "../../../crates/porygon/examples/roster/catalog.rs"]
mod catalog;
#[path = "../../../crates/porygon/examples/arena/interval.rs"]
mod interval;
#[path = "../../../crates/porygon/examples/arena/simple.rs"]
mod simple;
#[path = "../src/clock.rs"]
mod clock;

use catalog::{Bank, FINGERPRINT, OPTIONS, Result, WEIGHTS, best, check, roster, team};
use pikapro::{Format, SideId, Team, data::{SpeciesId,Stat}};
use pikapro_protocol::details_species;
use pikapro_validate::{SetInfo, check_preset};
use porygon::{Manifest, Runner, Search, Shard, Teams, agent::Agent, agents::Heuristic,
              contract::Fnv1a, exchange::Exchange, play_verified, shard::hex};
use std::{collections::{BTreeMap,HashSet}, io::{self,Write}, thread, time::Duration};

const HELP: &str = "draft trial
  Choose between two legal parents and six validated recombinations without seeing the rival.
  Run two panels against Simple, Exchange48 and Duel, writing half-point scores to stdout.
  Example: cargo run --offline --release --manifest-path probes/search/Cargo.toml --example draft -- trial > family.tsv";
const FIRST: u64 = 747110400;
const TRIAL: u64 = 743833600;
const STEP: u64 = 3276800;
const SIZE: usize = 16384;
const BATCH: usize = 128;
const MASKS: [u8;OPTIONS] = [0,63,7,56,21,42,25,38];
const ARMS: [&str;5] = ["stats","shuffled","learned","parent","first"];
const HEADER: &str = "panel\trival\tseed\tstats\tshuffled\tlearned\tparent\tp1\tp2\tturns\tdecisions\tdigest";
type Roster = [SpeciesId;6];
type Table = BTreeMap<SpeciesId,f64>;

fn ids(t: &Team) -> Roster {
    std::array::from_fn(|i| details_species(t.sets[i].species))
}

fn valid(team: &Team) -> bool {
    let info: Vec<_> = team.sets.iter().map(|s| SetInfo::new(s,"",false)).collect();
    let result = check_preset(&Format::gen9_ou(),team,&info);
    result.messages.is_empty() && result.team==*team
}

struct Family {
    candidates: [Team;OPTIONS],
    foe: Team,
}

fn draw(source: &Teams,seed: u64) -> Result<Option<Family>> {
    let parents = [team(source,seed)?,team(source,seed ^ (1<<48))?];
    let mut unique = HashSet::new();
    for parent in &parents {
        if ids(parent).into_iter().any(|s| !unique.insert(s)) { return Ok(None); }
    }
    let candidates = MASKS.map(|mask| Team::new((0..6)
        .map(|i| parents[usize::from((mask>>i)&1)].sets[i].clone()).collect()));
    if candidates.iter().any(|t| !valid(t)) { return Ok(None); }
    let foe = team(source,seed ^ (1<<49))?;
    if !valid(&foe) { return Err(format!("illegal opponent at {seed}")); }
    Ok(Some(Family { candidates,foe }))
}

struct Menu {
    seed: u64,
    candidates: [Roster;OPTIONS],
    choices: [usize;4],
}

fn reserve(seen: &mut HashSet<Roster>, family: &Family) -> bool {
    let mut rosters = family.candidates.each_ref().map(ids).to_vec();
    rosters.push(ids(&family.foe));
    for i in 0..rosters.len() {
        rosters[i].sort_unstable();
        if seen.contains(&rosters[i]) || rosters[..i].contains(&rosters[i]) { return false; }
    }
    seen.extend(rosters);
    true
}

fn window(source: &Teams, seen: &mut HashSet<Roster>, first: u64, n: usize) -> Result<Vec<Menu>> {
    let mut menus = Vec::with_capacity(n);
    let mut overlaps = 0;
    for seed in first..first+32768 {
        let Some(family) = draw(source,seed)? else { continue };
        if !reserve(seen,&family) {
            overlaps += 1;
            eprintln!("repeated roster at {seed}");
            continue;
        }
        menus.push(Menu { seed,candidates:family.candidates.each_ref().map(ids),choices:[0;4] });
        if menus.len()==n {
            eprintln!("first={first} last={seed} invalid={} overlaps={overlaps}",
                seed+1-first-n as u64-overlaps);
            return Ok(menus);
        }
    }
    Err(format!("insufficient legal families at {first}"))
}

fn schedule(bank: &Bank, sets: &Teams) -> Result<Vec<Vec<Menu>>> {
    let mut seen = check(bank)?;
    let uniform = Teams::gen9ou_uniform()?;
    for cell in 0..6 {
        let first = 724172800+STEP*cell;
        let source = if cell<3 { sets } else { &uniform };
        for key in first..first+2*SIZE as u64 {
            if !seen.insert(roster(source,key)?) { return Err(format!("prior changed at {key}")); }
        }
    }
    window(sets,&mut seen,TRIAL,4)?;
    let before = seen.len();
    let menus = (0..6).map(|i| window(sets,&mut seen,FIRST+i*STEP,SIZE)).collect::<Result<Vec<_>>>()?;
    if seen.len()!=before+6*SIZE*(OPTIONS+1) { return Err("repeated draft family".into()); }
    eprintln!("prior={before} distinct={}",seen.len());
    Ok(menus)
}

fn tables(bank: &Bank) -> [Table;3] {
    let dex = Format::gen9_ou().dex;
    std::array::from_fn(|i| bank.0.iter().map(|(&id,ratings)| {
        let value = if i==0 {
            let stats = dex.species(id).base_stats;
            Stat::ALL.into_iter().map(|s| f64::from(stats[s])).sum()
        } else { ratings[i-1].member };
        (id,value)
    }).collect())
}

fn score(table: &Table, candidates: &[Roster;OPTIONS]) -> Result<[f64;OPTIONS]> {
    let mut sums = [0.;OPTIONS];
    for (sum,roster) in sums.iter_mut().zip(candidates) {
        for id in roster { *sum += *table.get(id).ok_or("unrated draft species")?; }
    }
    Ok(sums)
}

fn cpu() -> Result<Duration> {
    clock::read_clock(libc::CLOCK_PROCESS_CPUTIME_ID).ok_or_else(|| "no process clock".into())
}

fn select(menus: &mut [Menu], tables: &[Table;3], rotation: usize) -> Result<[u128;3]> {
    let mut ns = [0;3];
    for (b,group) in menus.chunks_mut(BATCH).enumerate() {
        for j in 0..3 {
            let i = (rotation+b+j)%3;
            let start = cpu()?;
            for menu in group.iter_mut() {
                let sums = score(&tables[i],&menu.candidates)?;
                menu.choices[i] = best(sums);
            }
            ns[i] += cpu()?.checked_sub(start).ok_or("clock reversal")?.as_nanos();
        }
    }
    for menu in menus {
        let sums = score(&tables[2],&menu.candidates)?;
        menu.choices[3] = best([sums[0],sums[1]]);
    }
    Ok(ns)
}

struct Scores {
    points: [u8;5],
    line: String,
}

struct Panel<'a> {
    index: usize,
    source: &'a Teams,
    peer: &'a dyn Agent,
    manifests: [Manifest;OPTIONS],
}

impl<'a> Panel<'a> {
    fn new(index: usize, source: &'a Teams, peer: &'a dyn Agent) -> Self {
        let manifests = std::array::from_fn(|i| Manifest::gen9ou(format!("porygon:crossover-{}",MASKS[i]),
            format!("{}/{}",Heuristic.name(),peer.name())));
        Self { index,source,peer,manifests }
    }

    fn play(&self, menu: &Menu) -> Result<Scores> {
        let family = draw(self.source,menu.seed)?.ok_or("reserved family changed")?;
        if family.candidates.each_ref().map(ids)!=menu.candidates { return Err("candidate changed".into()); }
        let mut scores = [[0u8;OPTIONS];2];
        let mut digest = Fnv1a::new();
        let (mut turns,mut decisions) = (0,0);
        for (i,own) in family.candidates.iter().enumerate() {
            for me in SideId::BOTH {
                let agents = SideId::BOTH.map(|s| if s==me { &Heuristic as &dyn Agent } else { self.peer });
                let teams = SideId::BOTH.map(|s| if s==me { own.clone() } else { family.foe.clone() });
                let game = play_verified(&Runner::new(agents),teams,menu.seed)
                    .map_err(|e| format!("{} mask={} {me:?}: {e}",menu.seed,MASKS[i]))?;
                turns += usize::from(game.turns);
                decisions += game.decisions.len();
                scores[me.index()][i] = game.winner.map_or(1,|s| 2*u8::from(s==me));
                let tape = Shard::new(&self.manifests[i],menu.seed,me==SideId::P2,
                    game.outcome,game.turns,game.decisions);
                digest.write(&tape.encode());
            }
        }
        let [stats,shuffled,learned,parent] = menu.choices;
        let points = [stats,shuffled,learned,parent,0].map(|i| scores[0][i]+scores[1][i]);
        let [a,b] = scores.map(|x| x.map(|y| y.to_string()).join(","));
        let line = format!("{}\t{}\t{}\t{stats}\t{shuffled}\t{learned}\t{parent}\t{a}\t{b}\t{turns}\t{decisions}\t{}\n",
            self.index,self.peer.name(),menu.seed,hex(&digest.digest()));
        Ok(Scores { line,points })
    }

    fn run(&self, menus: &[Menu]) -> Result<Vec<Scores>> {
        thread::scope(|scope| {
            let jobs = menus.chunks(menus.len().div_ceil(4)).map(|group| scope.spawn(move ||
                group.iter().map(|m| self.play(m)).collect::<Result<Vec<_>>>()
            )).collect::<Vec<_>>();
            let mut rows = Vec::with_capacity(menus.len());
            for job in jobs { rows.extend(job.join().map_err(|_| "draft worker panicked")??); }
            if rows.len()!=menus.len() { return Err("missing draft scores".into()); }
            Ok(rows)
        })
    }
}

fn report(rows: &[Scores]) -> [bool;4] {
    let total: [usize;5] = std::array::from_fn(|i| rows.iter().map(|r| usize::from(r.points[i])).sum());
    eprintln!("half_points={total:?}");
    [0,1,3,4].map(|i| {
        let mut hist = [0;9];
        for row in rows { hist[usize::from(4+row.points[2]-row.points[i])] += 1; }
        let gain = (total[2] as f64-total[i] as f64)/(4.*rows.len() as f64);
        let lower = interval::lower_at(&hist,480.);
        eprintln!("learned vs {} gain={gain:.8} lower={lower:.8} hist={hist:?}",ARMS[i]);
        lower>0.
    })
}

fn matched([stats,shuffled,learned]: [u128;3]) -> bool {
    [stats,shuffled].into_iter().all(|n| n>0 && (95*n..=105*n).contains(&(100*learned)))
}

fn run() -> Result<()> {
    let bank = Bank::load(WEIGHTS)?;
    let sets = Teams::gen9ou_sets()?;
    let mut windows = schedule(&bank,&sets)?;
    let tables = tables(&bank);
    let duel = Search::default();
    let exchange = Exchange::decode(include_str!("../../../crates/porygon/tests/fixtures/exchange48.txt"))?;
    let peers = [&simple::Simple as &dyn Agent,&exchange,&duel];
    let mut clocks = true;
    eprintln!("draft-1 weights={FINGERPRINT} arms={ARMS:?}");
    for (i,window) in windows.iter_mut().enumerate() {
        let ns = select(window,&tables,i)?;
        eprintln!("window={i} selection_ns={ns:?} matched={}",matched(ns));
        clocks &= matched(ns);
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out,"{HEADER}").map_err(|e| e.to_string())?;
    let mut digest = Fnv1a::new();
    for bytes in [include_bytes!("draft.rs").as_slice(),include_bytes!("../src/clock.rs"),
        include_bytes!("../../../crates/porygon/examples/roster/catalog.rs"),
        include_bytes!("../../../crates/porygon/examples/arena/interval.rs"),
        include_bytes!("../../../crates/porygon/examples/arena/simple.rs"),include_bytes!("../Cargo.lock"),
        FINGERPRINT.as_bytes()] { digest.write(bytes); }
    let mut passed = [0;4];
    for (i,window) in windows.iter().enumerate() {
        let panel = Panel::new(i/3,&sets,peers[i%3]);
        let rows = panel.run(window)?;
        for row in &rows {
            out.write_all(row.line.as_bytes()).map_err(|e| e.to_string())?;
            digest.write(row.line.as_bytes());
        }
        out.flush().map_err(|e| e.to_string())?;
        eprintln!("panel={} peer={}",panel.index,panel.peer.name());
        for (n,ok) in passed.iter_mut().zip(report(&rows)) { *n += usize::from(ok); }
    }
    eprintln!("verified={} digest={} passed={passed:?} matched={clocks}",6*SIZE*2*OPTIONS,hex(&digest.digest()));
    if !clocks || passed!=[6;4] { return Err("draft gate failed".into()); }
    Ok(())
}

fn main() -> Result<()> {
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [mode] if mode=="trial" => run(),
        [mode] if mode=="--help" || mode=="-h" => { println!("{HELP}"); Ok(()) }
        _ => Err(HELP.into()),
    }
}

#[test]
fn crossover_keeps_complete_sets_and_rejects_the_entire_repeated_family() {
    let sets = Teams::gen9ou_sets().unwrap();
    let mut seen = HashSet::new();
    let menus = window(&sets,&mut seen,TRIAL,4).unwrap();
    assert_eq!(seen.len(),36);
    for menu in &menus {
        let family = draw(&sets,menu.seed).unwrap().unwrap();
        for (candidate,mask) in family.candidates.iter().zip(MASKS) {
            assert!(valid(candidate));
            for j in 0..6 {
                let parent = usize::from((mask>>j)&1);
                assert_eq!(candidate.sets[j],family.candidates[parent].sets[j]);
            }
        }
        for j in 0..6 { assert_eq!(MASKS.iter().filter(|&&m| m&(1<<j)!=0).count(),4); }
        let mut last = ids(&family.foe);
        last.sort_unstable();
        let mut one = HashSet::from([last]);
        assert!(!reserve(&mut one,&family));
        assert_eq!(one,HashSet::from([last]));
    }
}

#[test]
fn scores_replay_in_worker_order_and_ignore_the_order_of_ranking() {
    let sets = Teams::gen9ou_sets().unwrap();
    let mut menus = window(&sets,&mut HashSet::new(),TRIAL,4).unwrap();
    let bank = Bank::load(WEIGHTS).unwrap();
    let table = tables(&bank);
    select(&mut menus,&table,0).unwrap();
    let panel = Panel::new(0,&sets,&simple::Simple);
    let rows = panel.run(&menus).unwrap();
    select(&mut menus,&table,1).unwrap();
    for (menu,row) in menus.iter().zip(rows) {
        let family = draw(&sets,menu.seed).unwrap().unwrap();
        let dex = Format::gen9_ou().dex;
        let stats = menu.candidates.map(|r| r.into_iter().map(|s| {
            let data = dex.species(s).base_stats;
            Stat::ALL.into_iter().map(|t| f64::from(data[t])).sum::<f64>()
        }).sum());
        assert_eq!(menu.choices[0],best(stats));
        let values = family.candidates.each_ref().map(|t| t.sets.iter()
            .map(|m| bank.values(m.species).unwrap()[1].member).sum());
        assert_eq!(menu.choices[2],best(values));
        assert_eq!(menu.choices[3],best([values[0],values[1]]));
        assert_eq!(row.line,panel.play(menu).unwrap().line);
        assert!(score(&Table::new(),&menu.candidates).is_err());
    }
}

#[test]
fn clocks_require_both_controls_and_include_five_percent_boundary() {
    assert!(matched([100,100,105]));
    assert!(matched([100,100,95]));
    assert!(!matched([100,99,105]));
    assert!(!matched([101,100,95]));
    assert!(!matched([0;3]));
}
