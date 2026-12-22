use super::{FIRST, GAMES, interval::lower_at, prior::{self, Bank, Result, generate, generator, opening, roster},
    rollout::{Cost, Planner, Root, intervene, points}, simple::Simple, zero};
use pikapro::{Choice, SideId};
use pikapro_protocol::format_choice;
use porygon::{agent::Agent, contract::{DONOR_REV, Fnv1a, Stream, rng_for, stream_seed},
    exchange::Exchange, shard::hex};
use std::{collections::HashSet, io::{self,Write}, thread};

const START: [u64;2] = [534118400,537395200];
const PAIRS: usize = 8192;
const WORKERS: usize = 6;
const HEADER: &str = "rival\tdraw\tseat\tmenu\tnumber\tmatched\ttries_number\ttries_matched\tbase\tcoarse\texact\tscores_coarse\tscores_exact\trollouts\tturns\tdecisions\trefused\tbase_points\tcoarse_points\texact_points\tlive_turns\tlive_decisions\tlive_refused\tdigest\n";

pub(super) fn incumbent() -> Result<Exchange> {
    Exchange::decode(include_str!("../../tests/fixtures/exchange48.txt"))
}

fn bank() -> Result<Bank> {
    let source = generator()?;
    let mut seen = HashSet::new();
    let bank = Bank::build(&source,prior::COUNT,&mut seen)?;
    for (first,n) in [(FIRST,GAMES),(zero::START[0],zero::PAIRS),(zero::START[1],zero::PAIRS),
                      (START[0],PAIRS),(START[1],PAIRS)] {
        for key in 2*first..2*(first+n as u64) {
            if !seen.insert(roster(&generate(&source,key)?)) {
                return Err(format!("roster overlap at {key}"));
            }
        }
    }
    eprintln!("unique_rosters={}",seen.len());
    Ok(bank)
}

struct Row {
    line: String,
    points: [u8;3],
    changed: [bool;2],
    rollouts: Cost,
    live: Cost,
}

fn row(draw: u64, me: SideId, teams: &[pikapro::Team;2], bank: &Bank, policy: &Exchange, rival: &dyn Agent) -> Result<Row> {
    let planner = Planner { bank, policy, own: &teams[me.index()] };
    let battle = opening(&teams[0],&teams[1],SideId::P1,stream_seed(draw,Stream::Battle))?;
    let agent = if me == SideId::P1 { Stream::AgentP1 } else { Stream::AgentP2 };
    let plan = planner.choose(Root::capture(&battle,me)?, rng_for(draw,agent))?;
    let mut score = [0;3];
    let mut live = Cost::default();
    let mut digest = Fnv1a::new();
    digest.write(&plan.digest);
    let mut control = None;
    for (i,j) in [plan.base,plan.selected[0],plan.selected[1]].into_iter().enumerate() {
        let (game,initial) = intervene(teams,draw,me,policy,rival,Choice::single(plan.menu[j]))?;
        if initial != Choice::single(plan.menu[plan.base]) { return Err("incumbent changed".into()); }
        if i == 0 { control = Some(game.digest); }
        if j == plan.base && Some(game.digest) != control {
            return Err("identical policies diverged".into());
        }
        score[i] = points(&game,me);
        live.add(&game);
        digest.write(&game.digest);
    }
    let menu = plan.menu.iter().map(|&a| format_choice(&Choice::single(a),1)).collect::<Vec<_>>().join(",");
    let [n,m] = plan.counts;
    let [tn,tm] = plan.examined;
    let [a,b] = plan.selected;
    let [sa,sb] = plan.scores.each_ref().map(|v| v.iter().map(u8::to_string).collect::<Vec<_>>().join(","));
    let [x,y,z] = score;
    let cost = plan.cost;
    let line = format!("{}\t{draw}\t{me:?}\t{menu}\t{n}\t{m}\t{tn}\t{tm}\t{}\t{a}\t{b}\t{sa}\t{sb}\t{}\t{}\t{}\t{}\t{x}\t{y}\t{z}\t{}\t{}\t{}\t{}\n",
        rival.name(),plan.base,cost.games,cost.turns,cost.decisions,cost.refused,
        live.turns,live.decisions,live.refused,hex(&digest.digest()));
    Ok(Row { line, points: score, changed: plan.selected.map(|s| s != plan.base), rollouts: cost, live })
}

fn window(start: u64, n: usize, bank: &Bank, policy: &Exchange, rival: &dyn Agent) -> Result<Vec<[Row;2]>> {
    thread::scope(|scope| {
        let tasks: Vec<_> = (0..WORKERS).map(|worker| scope.spawn(move || {
            let source = generator()?;
            (n*worker/WORKERS..n*(worker+1)/WORKERS).map(|offset| {
                let draw = start + offset as u64;
                let teams = [generate(&source,2*draw)?,generate(&source,2*draw+1)?];
                let play = |me| row(draw,me,&teams,bank,policy,rival)
                    .map_err(|e| format!("draw {draw} seat {me:?}: {e}"));
                Ok([play(SideId::P1)?,play(SideId::P2)?])
            }).collect::<Result<Vec<_>>>()
        })).collect();
        let mut rows = Vec::with_capacity(n);
        for task in tasks {
            rows.extend(task.join().map_err(|_| "rollout worker panicked")??);
        }
        if rows.len() != n { return Err("incomplete draws".into()); }
        Ok(rows)
    })
}

fn report(rows: &[[Row;2]]) -> bool {
    let n = rows.len() as f64;
    let total = |i: usize| rows.iter().flatten().map(|r| usize::from(r.points[i])).sum::<usize>();
    let changed = [0,1].map(|i| rows.iter().flatten().filter(|r| r.changed[i]).count());
    let skipped = rows.iter().flatten().filter(|r| r.rollouts.games == 0).count();
    eprintln!("pairs={} half_points={:?} changed={changed:?} unsupported={skipped}",rows.len(),[0,1,2].map(total));
    for (label,live) in [("trial",true),("rollouts",false)] {
        let mut cost = Cost::default();
        for r in rows.iter().flatten() {
            let work = if live { &r.live } else { &r.rollouts };
            cost.games += work.games;
            cost.decisions += work.decisions;
            cost.turns += work.turns;
            cost.refused += work.refused;
        }
        eprintln!("{label} {cost:?}");
    }
    let mut pass = true;
    for (j,label) in ["base","coarse"].into_iter().enumerate() {
        let mut hist = [0;9];
        for pair in rows {
            let sum = |i: usize| pair.iter().map(|r| usize::from(r.points[i])).sum::<usize>();
            hist[4+sum(2)-sum(j)] += 1;
        }
        let gain = (total(2) as f64-total(j) as f64)/(4.*n);
        let variance = hist.iter().enumerate().map(|(k,&c)| c as f64*(k as f64/4.-1.-gain).powi(2)).sum::<f64>();
        let se = (variance / (n*(n-1.))).sqrt();
        let lower = lower_at(&hist,80.);
        eprintln!("exact vs {label} gain={gain:.8} se={se:.8} lower={lower:.8} hist={hist:?}");
        pass &= lower>0.;
    }
    pass
}

pub(super) fn run() -> Result<()> {
    let bank = bank()?;
    let policy = incumbent()?;
    let mut id = Fnv1a::new();
    for bytes in [DONOR_REV.as_bytes(), include_bytes!("../../../../Cargo.lock").as_slice(),
                  include_bytes!("../random.rs"), include_bytes!("rollout.rs"), include_bytes!("trial.rs"),
                  include_bytes!("zero.rs"), include_bytes!("prior.rs"), include_bytes!("play.rs"),
                  include_bytes!("../arena/simple.rs"), include_bytes!("../arena/interval.rs"),
                  include_bytes!("../../src/agents.rs"), include_bytes!("../../src/damage.rs"),
                  include_bytes!("../../src/contract.rs"), policy.name().as_bytes(), HEADER.as_bytes()] {
        id.write(bytes);
    }
    eprintln!("gen9randombattle-rollout-1 policy={} workers={WORKERS}",policy.name());
    let mut output = io::BufWriter::new(io::stdout().lock());
    output.write_all(HEADER.as_bytes()).map_err(|e| e.to_string())?;
    let mut passed = true;
    for (start, rival) in START.into_iter().zip([&Simple as &dyn Agent,&policy]) {
        let rows = window(start,PAIRS,&bank,&policy,rival)?;
        for row in rows.iter().flatten() {
            id.write(row.line.as_bytes());
            output.write_all(row.line.as_bytes()).map_err(|e| e.to_string())?;
        }
        output.flush().map_err(|e| e.to_string())?;
        eprintln!("rival={} start={start}",rival.name());
        passed &= report(&rows);
    }
    eprintln!("verified={} digest={} passed={passed}", PAIRS*12, hex(&id.digest()));
    if !passed { return Err("opening screen failed".into()); }
    Ok(())
}

#[test]
fn no_support_plays_the_same_tape_in_both_arms() {
    let bank = Bank::build(&generator().unwrap(),0,&mut HashSet::new()).unwrap();
    let policy = incumbent().unwrap();
    for rival in [&Simple as &dyn Agent,&policy] {
        let rows = window(540672001,6,&bank,&policy,rival).unwrap();
        for r in rows.iter().flatten() {
            assert_eq!(r.rollouts.games,0);
            assert_eq!(r.live.games,3);
            assert_eq!(r.points,[r.points[0];3]);
            assert_eq!(r.line.split('\t').count(), HEADER.split('\t').count());
        }
        assert!(!report(&rows));
    }
}
