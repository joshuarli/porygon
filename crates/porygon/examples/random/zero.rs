use super::{FIRST, GAMES, interval::lower_at, play::verified, prior, simple::Simple};
use pikapro::{BattleRng, Choice, LegalActions, SideId, Team};
use pikapro_rl::{baselines::MaxBasePowerPolicy, policy::Policy as _};
use pikapro_view::PlayerView;
use porygon::{agent::Agent, contract::{DONOR_REV, Fnv1a}, exchange::Exchange,
    policy::Policy, shard::hex, student::Student};
use prior::{Result, generate, generator, roster};
use std::{collections::HashSet, io::{self, Write}, thread};

pub(super) const START: [u64;2] = [524288000,527564800];
pub(super) const PAIRS: usize = 32768;
const WORKERS: usize = 4;
const NAMES: [&str;4] = ["epoch64","student32","exchange48","soft"];
const THRESHOLD: f64 = 240.;

struct Power;

impl Agent for Power {
    fn name(&self) -> &str { "pikapro-max-base-power" }

    fn decide(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        Some(MaxBasePowerPolicy.choose(view, legal, rng))
    }
}

fn epoch() -> Result<Policy> {
    let mut fields = include_str!("../../tests/fixtures/epoch64.txt").split_whitespace();
    let expected = fields.next().ok_or("missing epoch64 identity")?;
    let weights = fields.map(str::parse::<f64>).collect::<std::result::Result<Vec<_>,_>>()
        .map_err(|e| e.to_string())?;
    let agent = Policy::new(weights.try_into().map_err(|_| "wrong epoch64 width")?);
    if agent.name() != expected { return Err("epoch64 identity changed".into()); }
    Ok(agent)
}

fn agents() -> Result<[Box<dyn Agent>;4]> {
    Ok([Box::new(epoch()?),
        Box::new(Student::decode(include_str!("../../tests/fixtures/student32.txt"))?),
        Box::new(Exchange::decode(include_str!("../../tests/fixtures/exchange48.txt"))?),
        Box::new(Student::decode(include_str!("../../../../probes/search/evidence/distill/soft.txt"))?)])
}

fn preflight() -> Result<usize> {
    let source = generator()?;
    let mut seen = HashSet::new();
    for (first,n) in [(prior::BANK,prior::COUNT), (FIRST*2,2*GAMES),
                      (START[0]*2,2*PAIRS), (START[1]*2,2*PAIRS)] {
        for key in first..first+n as u64 {
            if !seen.insert(roster(&generate(&source,key)?)) {
                return Err(format!("repeated roster at {key}"));
            }
        }
    }
    Ok(seen.len())
}

#[derive(Default)]
struct Pair {
    score: [[u8;2];4],
    turns: [usize;4],
    decisions: [usize;4],
    refused: [usize;4],
    digest: [u8;32],
}

fn pair(draw: u64, teams: &[Team;2], models: &[Box<dyn Agent>;4], rival: &dyn Agent) -> Result<Pair> {
    let mut pair = Pair::default();
    let mut hash = Fnv1a::new();
    for (i, model) in models.iter().enumerate() {
        for seat in SideId::BOTH {
            let players = SideId::BOTH.map(|s| if s == seat { &**model } else { rival });
            let game = verified(teams, draw, players)
                .map_err(|e| format!("{draw} {seat:?} {}: {e}", NAMES[i]))?;
            pair.score[i][seat.index()] = match game.result.winner {
                None => 1,
                Some(winner) => u8::from(winner == seat) * 2,
            };
            pair.turns[i] += usize::from(game.result.turns);
            pair.decisions[i] += game.decisions;
            pair.refused[i] += game.refused;
            hash.write(&game.digest);
        }
    }
    pair.digest = hash.digest();
    Ok(pair)
}

fn window(start: u64, n: usize, models: &[Box<dyn Agent>;4], rival: &dyn Agent) -> Result<Vec<Pair>> {
    thread::scope(|scope| {
        let tasks: Vec<_> = (0..WORKERS).map(|worker| scope.spawn(move || {
            let source = generator()?;
            (n*worker/WORKERS..n*(worker+1)/WORKERS).map(|offset| {
                let draw = start + offset as u64;
                let teams = [generate(&source,2*draw)?,generate(&source,2*draw+1)?];
                pair(draw,&teams,models,rival)
            }).collect::<Result<Vec<_>>>()
        })).collect();
        let mut rows = Vec::with_capacity(n);
        for task in tasks {
            rows.extend(task.join().map_err(|_| "battle worker panicked")??);
        }
        if rows.len() != n { return Err("incomplete window".into()); }
        Ok(rows)
    })
}

fn score(row: &Pair, i: usize) -> usize {
    row.score[i].iter().map(|&x| usize::from(x)).sum()
}

fn report(rows: &[Pair]) {
    let n = rows.len() as f64;
    for (i, label) in NAMES.iter().enumerate() {
        let total = rows.iter().map(|r| score(r,i)).sum::<usize>();
        let draws = rows.iter().flat_map(|r| r.score[i]).filter(|&x| x == 1).count();
        let turns = rows.iter().map(|r| r.turns[i]).sum::<usize>();
        let decisions = rows.iter().map(|r| r.decisions[i]).sum::<usize>();
        let refused = rows.iter().map(|r| r.refused[i]).sum::<usize>();
        eprintln!("{label} half_points={total} score={:.8} draws={draws} turns={turns} decisions={decisions} refused={refused}",
            total as f64 / (4.*n));
        for (j, base) in NAMES[..i].iter().enumerate() {
            let mut hist = [0;9];
            for row in rows { hist[4+score(row,i)-score(row,j)] += 1; }
            let gain = hist.iter().enumerate().map(|(k,&c)| c as f64*(k as f64/4.-1.)).sum::<f64>() / n;
            let variance = hist.iter().enumerate().map(|(k,&c)| c as f64*(k as f64/4.-1.-gain).powi(2)).sum::<f64>();
            let se = (variance / (n*(n-1.))).sqrt();
            let lower = lower_at(&hist, THRESHOLD);
            eprintln!("{label} vs {base} gain={gain:.8} se={se:.8} lower={lower:.8} passed={}", lower>0.);
        }
    }
}

fn header() -> String {
    let mut line = "rival\tdraw".to_string();
    for model in NAMES {
        for field in ["p1","p2","turns","decisions","refused"] {
            line.push_str(&format!("\t{model}_{field}"));
        }
    }
    line + "\tdigest\n"
}

pub(super) fn run() -> Result<()> {
    let models = agents()?;
    let mut id = Fnv1a::new();
    for bytes in [DONOR_REV.as_bytes(), include_bytes!("../../../../Cargo.lock").as_slice(),
                  include_bytes!("../random.rs"), include_bytes!("zero.rs"), include_bytes!("play.rs"),
                  include_bytes!("prior.rs"), include_bytes!("../arena/simple.rs"), include_bytes!("../arena/interval.rs"),
                  include_bytes!("../../src/agents.rs"), include_bytes!("../../src/damage.rs"),
                  include_bytes!("../../src/contract.rs")] {
        id.write(bytes);
    }
    for (name,agent) in NAMES.iter().zip(&models) {
        id.write(agent.name().as_bytes());
        eprintln!("{name} {}", agent.name());
    }
    eprintln!("gen9randombattle-zero-1 rosters={} workers={WORKERS} threshold={THRESHOLD}", preflight()?);
    let mut output = io::BufWriter::new(io::stdout().lock());
    let header = header();
    id.write(header.as_bytes());
    output.write_all(header.as_bytes()).map_err(|e| e.to_string())?;
    for (start, rival) in START.into_iter().zip([&Simple as &dyn Agent,&Power]) {
        let rows = window(start,PAIRS,&models,rival)?;
        for (offset,row) in rows.iter().enumerate() {
            let mut line = format!("{}\t{}",rival.name(),start+offset as u64);
            for (i,[a,b]) in row.score.iter().enumerate() {
                line.push_str(&format!("\t{a}\t{b}\t{}\t{}\t{}",row.turns[i],row.decisions[i],row.refused[i]));
            }
            line.push_str(&format!("\t{}\n",hex(&row.digest)));
            id.write(line.as_bytes());
            output.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
        }
        output.flush().map_err(|e| e.to_string())?;
        eprintln!("{} start={start} pairs={PAIRS} games={}",rival.name(), PAIRS*8);
        report(&rows);
    }
    eprintln!("verified={} digest={}", PAIRS*16, hex(&id.digest()));
    Ok(())
}

#[test]
fn both_seats_replay_and_workers_preserve_order() {
    let models = agents().unwrap();
    let source = generator().unwrap();
    for (start,rival) in [(530841600,&Simple as &dyn Agent),(530841604,&Power)] {
        let rows = window(start,4,&models,rival).unwrap();
        for (offset,row) in rows.iter().enumerate() {
            let k = start + offset as u64;
            let teams = [generate(&source,2*k).unwrap(),generate(&source,2*k+1).unwrap()];
            let serial = pair(k,&teams,&models,rival).unwrap();
            assert_eq!(row.digest,serial.digest);
            assert_eq!(row.score,serial.score);
            assert!(row.decisions.iter().all(|&d| d>=2));
            assert!((0..4).all(|i| score(row,i)<=4));
        }
    }
}
