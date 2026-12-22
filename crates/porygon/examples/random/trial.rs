use super::{FIRST, GAMES, interval::lower_at, prior::{self, Bank, Result, generate, generator, opening, roster},
    rollout::{Cost, Experiment, Planner, Root, intervene, points}, simple::Simple, zero};
use pikapro::{Choice, SideId};
use pikapro_protocol::format_choice;
use porygon::{agent::Agent, contract::{DONOR_REV, Fnv1a, Stream, rng_for, stream_seed},
    exchange::Exchange, shard::hex};
use std::{collections::HashSet, io::{self,Write}, thread};

const START: [u64;2] = [534118400,537395200];
const REPLIES: [u64;2] = [566886400,570163200];
const PAIRS: usize = 8192;
const SELECTION: [u64;3] = [596377600,599654400,602931200];
const TEST_PAIRS: usize = 32768;
const WORKERS: usize = 6;
fn header(experiment: Experiment) -> String {
    let arms = experiment.arms();
    let mut columns = ["rival","draw","seat","menu","number","matched"].map(String::from).to_vec();
    let tries = match experiment {
        Experiment::Prior => ["tries_number","tries_matched"],
        Experiment::Replies | Experiment::Select(_) => ["tries_mirror","tries_simple"],
    };
    columns.extend(tries.map(String::from));
    columns.push("base".into());
    columns.extend(arms.iter().map(|&name| name.to_string()));
    columns.extend(experiment.scores().iter().map(|name| format!("scores_{name}")));
    columns.extend(["rollouts","turns","decisions","refused","base_points"].map(String::from));
    columns.extend(arms.iter().map(|name| format!("{name}_points")));
    columns.extend(["live_turns","live_decisions","live_refused","digest"].map(String::from));
    columns.join("\t") + "\n"
}

pub(super) fn incumbent() -> Result<Exchange> {
    Exchange::decode(include_str!("../../tests/fixtures/exchange48.txt"))
}

fn bank(windows: &[(u64,usize)]) -> Result<Bank> {
    let source = generator()?;
    let mut seen = HashSet::new();
    let bank = Bank::build(&source,prior::COUNT,&mut seen)?;
    let mut draws = vec![(FIRST,GAMES),(zero::START[0],zero::PAIRS),(zero::START[1],zero::PAIRS),
                        (START[0],PAIRS),(START[1],PAIRS)];
    draws.extend_from_slice(windows);
    for (first,n) in draws {
        for key in 2*first..2*(first+n as u64) {
            if !seen.insert(roster(&generate(&source,key)?)) {
                return Err(format!("roster overlap at {key}"));
            }
        }
    }
    eprintln!("unique_rosters={}",seen.len());
    Ok(bank)
}

pub(super) fn through_selection(extra: &[(u64,usize)]) -> Result<Bank> {
    let mut windows = REPLIES.map(|first| (first,PAIRS)).to_vec();
    windows.extend(SELECTION.map(|first| (first,TEST_PAIRS)));
    windows.extend_from_slice(extra);
    bank(&windows)
}

pub(super) struct Row {
    pub(super) line: String,
    pub(super) points: Vec<u8>,
    pub(super) changed: Vec<bool>,
    pub(super) rollouts: Cost,
    pub(super) live: Cost,
}

fn row(experiment: Experiment, draw: u64, me: SideId, teams: &[pikapro::Team;2],
       bank: &Bank, policy: &Exchange, rival: &dyn Agent) -> Result<Row> {
    let planner = Planner { experiment, bank, policy, own: &teams[me.index()] };
    let battle = opening(&teams[0],&teams[1],SideId::P1,stream_seed(draw,Stream::Battle))?;
    let agent = if me == SideId::P1 { Stream::AgentP1 } else { Stream::AgentP2 };
    let plan = planner.choose(Root::capture(&battle,me)?, rng_for(draw,agent))?;
    let mut score = Vec::with_capacity(plan.selected.len()+1);
    let mut live = Cost::default();
    let mut digest = Fnv1a::new();
    digest.write(&plan.digest);
    let mut tapes = vec![None;plan.menu.len()];
    for j in std::iter::once(plan.base).chain(plan.selected.iter().copied()) {
        let (game,initial) = intervene(teams,draw,me,policy,rival,Choice::single(plan.menu[j]),None)?;
        if initial != Choice::single(plan.menu[plan.base]) { return Err("incumbent changed".into()); }
        if *tapes[j].get_or_insert(game.digest) != game.digest {
            return Err("identical policies diverged".into());
        }
        score.push(points(&game,me));
        live.add(&game);
        digest.write(&game.digest);
    }
    let menu = plan.menu.iter().map(|&a| format_choice(&Choice::single(a),1)).collect::<Vec<_>>().join(",");
    let [n,m] = plan.counts;
    let [tn,tm] = plan.examined;
    let selected = plan.selected.iter().map(usize::to_string).collect::<Vec<_>>().join("\t");
    let scores = plan.scores.iter().map(|v| v.iter().map(u8::to_string).collect::<Vec<_>>().join(","))
        .collect::<Vec<_>>().join("\t");
    let results = score.iter().map(u8::to_string).collect::<Vec<_>>().join("\t");
    let cost = plan.cost;
    let line = format!("{}\t{draw}\t{me:?}\t{menu}\t{n}\t{m}\t{tn}\t{tm}\t{}\t{selected}\t{scores}\t{}\t{}\t{}\t{}\t{results}\t{}\t{}\t{}\t{}\n",
        rival.name(),plan.base,cost.games,cost.turns,cost.decisions,cost.refused,
        live.turns,live.decisions,live.refused,hex(&digest.digest()));
    let changed = plan.selected.iter().map(|&s| s != plan.base).collect();
    Ok(Row { line, points: score, changed, rollouts: cost, live })
}

fn window(experiment: Experiment, start: u64, n: usize, bank: &Bank,
          policy: &Exchange, rival: &dyn Agent) -> Result<Vec<[Row;2]>> {
    paired(WORKERS,start,n,|draw,me,teams| row(experiment,draw,me,teams,bank,policy,rival))
}

pub(super) fn paired(workers: usize, start: u64, n: usize,
    process: impl Fn(u64,SideId,&[pikapro::Team;2])->Result<Row> + Sync) -> Result<Vec<[Row;2]>> {
    thread::scope(|scope| {
        let process = &process;
        let tasks: Vec<_> = (0..workers).map(|worker| scope.spawn(move || {
            let source = generator()?;
            (n*worker/workers..n*(worker+1)/workers).map(|offset| {
                let draw = start + offset as u64;
                let teams = [generate(&source,2*draw)?,generate(&source,2*draw+1)?];
                let play = |me| process(draw,me,&teams)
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

fn report(experiment: Experiment, mirror: bool, rows: &[[Row;2]]) -> bool {
    let (threshold,comparisons): (f64,&[(usize,usize)]) = match experiment {
        Experiment::Prior => (80.,&[(2,0),(2,1)]),
        Experiment::Replies if mirror => (120.,&[(1,0),(1,2),(3,0)]),
        Experiment::Replies => (120.,&[(2,0),(2,1),(3,0)]),
        Experiment::Select(_) => (120.,&[(5,0),(5,4)]),
    };
    compare(experiment.arms(),threshold,comparisons,rows)
}

pub(super) fn compare(arms: &[&str], threshold: f64, comparisons: &[(usize,usize)], rows: &[[Row;2]]) -> bool {
    let n = rows.len() as f64;
    let total = |i: usize| rows.iter().flatten().map(|r| usize::from(r.points[i])).sum::<usize>();
    let changed: Vec<_> = (0..arms.len()).map(|i| rows.iter().flatten().filter(|r| r.changed[i]).count()).collect();
    let totals: Vec<_> = (0..=arms.len()).map(total).collect();
    let skipped = rows.iter().flatten().filter(|r| r.rollouts.games == 0).count();
    eprintln!("pairs={} half_points={:?} changed={changed:?} unsupported={skipped}",rows.len(),totals);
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

    let label = |i: usize| if i == 0 { "base" } else { arms[i-1] };
    for &(i,j) in comparisons {
        let mut hist = [0;9];
        for pair in rows {
            let sum = |i: usize| pair.iter().map(|r| usize::from(r.points[i])).sum::<usize>();
            hist[4+sum(i)-sum(j)] += 1;
        }
        let gain = (totals[i] as f64-totals[j] as f64)/(4.*n);
        let variance = hist.iter().enumerate().map(|(k,&c)| c as f64*(k as f64/4.-1.-gain).powi(2)).sum::<f64>();
        let se = (variance / (n*(n-1.))).sqrt();
        let lower = lower_at(&hist,threshold);
        eprintln!("{} vs {} gain={gain:.8} se={se:.8} lower={lower:.8} hist={hist:?}",label(i),label(j));
        pass &= lower>0.;
    }
    pass
}

pub(super) fn run(experiment: Experiment) -> Result<()> {
    let bank = match experiment {
        Experiment::Prior => bank(&[])?,
        Experiment::Replies => bank(&REPLIES.map(|first| (first,PAIRS)))?,
        Experiment::Select(_) => through_selection(&[])?,
    };
    let header = header(experiment);
    let policy = incumbent()?;
    let mut id = Fnv1a::new();
    for bytes in [DONOR_REV.as_bytes(), include_bytes!("../../../../Cargo.lock").as_slice(),
                  include_bytes!("../random.rs"), include_bytes!("rollout.rs"), include_bytes!("trial.rs"),
                  include_bytes!("zero.rs"), include_bytes!("prior.rs"), include_bytes!("play.rs"),
                  include_bytes!("../arena/simple.rs"), include_bytes!("../arena/interval.rs"),
                  include_bytes!("../../src/agents.rs"), include_bytes!("../../src/damage.rs"),
                  include_bytes!("../../src/contract.rs"), policy.name().as_bytes(), header.as_bytes()] {
        id.write(bytes);
    }
    let student;
    let mut rivals: Vec<&dyn Agent> = vec![&Simple,&policy];
    let (starts,pairs,version) = match experiment {
        Experiment::Prior => (START.as_slice(),PAIRS,"rollout-1"),
        Experiment::Replies => (REPLIES.as_slice(),PAIRS,"responses-1"),
        Experiment::Select(model) => {
            student = porygon::student::Student::decode(include_str!("../../tests/fixtures/student32.txt"))?;
            rivals.push(&student);
            id.write(include_bytes!("select.rs"));
            id.write(student.name().as_bytes());
            for v in model.slopes.iter().flatten() { id.write(&v.to_le_bytes()); }
            (SELECTION.as_slice(),TEST_PAIRS,"select-1")
        }
    };
    eprintln!("gen9randombattle-{version} policy={} workers={WORKERS}",policy.name());
    let mut output = io::BufWriter::new(io::stdout().lock());
    output.write_all(header.as_bytes()).map_err(|e| e.to_string())?;
    let mut passed = true;
    for (index, (&start,rival)) in starts.iter().zip(rivals).enumerate() {
        let rows = window(experiment,start,pairs,&bank,&policy,rival)?;
        for row in rows.iter().flatten() {
            id.write(row.line.as_bytes());
            output.write_all(row.line.as_bytes()).map_err(|e| e.to_string())?;
        }
        output.flush().map_err(|e| e.to_string())?;
        eprintln!("rival={} start={start}",rival.name());
        passed &= report(experiment,index == 1,&rows);
    }
    eprintln!("verified={} digest={} passed={passed}", starts.len()*pairs*2*(1+experiment.arms().len()), hex(&id.digest()));
    if !passed { return Err("opening screen failed".into()); }
    Ok(())
}

#[test]
fn no_support_plays_the_same_tape_in_both_arms() {
    let bank = Bank::build(&generator().unwrap(),0,&mut HashSet::new()).unwrap();
    let policy = incumbent().unwrap();
    let model = super::select::Model { slopes: [[0.;16];2] };
    for (experiment,first) in [(Experiment::Prior,540672001),(Experiment::Replies,573440000),
                               (Experiment::Select(&model),606208000)] {
        let rows = window(experiment,first,6,&bank,&policy,&Simple).unwrap();
        for r in rows.iter().flatten() {
            assert_eq!(r.rollouts.games,0);
            assert_eq!(r.live.games,experiment.arms().len()+1);
            assert_eq!(r.points,vec![r.points[0];r.live.games]);
            assert_eq!(r.line.split('\t').count(),header(experiment).split('\t').count());
        }
        assert!(!report(experiment,false,&rows));
        assert!(!report(experiment,true,&rows));
    }
}
