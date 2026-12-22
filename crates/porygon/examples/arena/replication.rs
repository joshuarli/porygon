use super::{FINAL, epoch64, hex, lead::Lead, openings::{self, Draw}, report, simple::Simple};
use pikapro::SideId;
use porygon::{Manifest, Runner, Search, Shard, Teams, agent::Agent, contract::Fnv1a,
    exchange::Exchange, play_verified, student::Student};
use std::{fs::File, io::{BufWriter, Write}, path::Path};

type Result<T> = std::result::Result<T, String>;
const POOLS: [&str; 3] = ["sets", "uniform", "hybrid"];
const CONTROLS: [&str; 3] = ["epoch64", "student32", "exchange48"];
const BLOCKS: usize = 6;
const PAIRS: usize = 12288;
const WORKERS: usize = 4;

fn first(panel: usize, pool: usize, peer: usize, block: usize) -> u64 {
    let index = ((panel * POOLS.len() + pool) * 2 + peer) * BLOCKS + block;
    671744000 + 32768 * index as u64
}

#[derive(Debug, PartialEq)]
struct Observation {
    seed: u64,
    points: [[u8;2];4],
    turns: usize,
    decisions: usize,
    digest: [u8;32],
}

impl Observation {
    fn scores(&self) -> [f64;4] {
        self.points.map(|[a,b]| f64::from(a+b) / 4.)
    }
}

fn play(d: &Draw, actors: [&dyn Agent;4], rival: &dyn Agent) -> Result<Observation> {
    let mut hash = Fnv1a::new();
    let mut points = [[0;2];4];
    let (mut turns, mut decisions) = (0,0);
    for (actor, seats) in actors.into_iter().zip(&mut points) {
        for (seat, score) in SideId::BOTH.into_iter().zip(seats) {
            let mut agents = [actor,rival];
            if seat == SideId::P2 { agents.swap(0,1); }
            let game = play_verified(&Runner::new(agents), d.teams.clone(), d.seed)
                .map_err(|e| format!("{} {} {seat:?} {e}", d.seed, actor.name()))?;
            *score = game.winner.map_or(1, |w| 2 * u8::from(seat == w));
            turns += game.turns as usize;
            decisions += game.decisions.len();
            let label = format!("replication/{}/{}/{seat:?}", actor.name(), rival.name());
            let manifest = Manifest::gen9ou(d.source, label);
            let tape = Shard::new(&manifest,d.seed,false,game.outcome,game.turns,game.decisions);
            hash.write(&tape.encode());
        }
    }
    Ok(Observation { seed:d.seed, points, turns, decisions, digest:hash.digest() })
}

fn collect(draws: &[Draw], actors: [&dyn Agent;4], rival: &dyn Agent) -> Result<Vec<Observation>> {
    std::thread::scope(|s| {
        let jobs = draws.chunks(draws.len().div_ceil(WORKERS)).map(|chunk| {
            s.spawn(move || chunk.iter().map(|d| play(d,actors,rival)).collect::<Result<Vec<_>>>())
        }).collect::<Vec<_>>();
        let mut rows = Vec::with_capacity(draws.len());
        for job in jobs {
            rows.extend(job.join().map_err(|_| "replication worker panicked")??);
        }
        Ok(rows)
    })
}

fn experiment(dir: &Path) -> std::result::Result<bool, Box<dyn std::error::Error>> {
    let lead = Lead::decode(openings::LEAD)?;
    let epoch = epoch64()?;
    let student = Student::decode(include_str!("../../tests/fixtures/student32.txt"))?;
    let exchange = Exchange::decode(include_str!("../../tests/fixtures/exchange48.txt"))?;
    let actors: [&dyn Agent;4] = [&lead, &epoch, &student, &exchange];
    if actors.map(Agent::name) != [
        "lead-33d9cae12b879925af1d55e785eefb608b06ae2607544004be827636152bc2e9", FINAL,
        "student-89ceade3d16c4ffec545f10b6ecde5bce00f68f97c9ee43c0b89b6d03ec3df62",
        "exchange-9133cb18c54c97f9340c0769f16f0b2651fa7a458cf8a46e7d6a43273be2f9e7"] {
        return Err("replication checkpoint mismatch".into());
    }
    let sets = Teams::gen9ou_sets()?;
    let uniform = Teams::gen9ou_uniform()?;
    let mut seen = openings::exclusions(&sets, &uniform)?;
    let mut draw = |seed, pool, n| openings::draw(&sets, &uniform, &mut seen, seed, pool, n);
    draw(openings::TRAIN,"train",openings::PAIRS)?;
    for (i,pool) in POOLS.into_iter().enumerate() {
        draw(openings::TEST+32768*i as u64,pool,openings::PAIRS)?;
    }
    for i in 0..4 { draw(478412800+32768*i,"train",16384)?; }
    for i in 0..24 { draw(481689600+32768*i,POOLS[i as usize/8],PAIRS)?; }
    draw(665190400,"train",5)?;
    for i in 0..29 {
        draw(668467200+32768*i,POOLS[i as usize/(2*BLOCKS)],PAIRS)?;
    }
    let mut rows = BufWriter::new(File::create_new(dir.join("pairs.tsv"))?);
    writeln!(rows,"seed\tlead48\tepoch64\tstudent32\texchange48")?;
    let mut blocks = File::create_new(dir.join("blocks.tsv"))?;
    writeln!(blocks,"panel\tpool\tpeer\tfirst\tlast\tpairs\tgames\tturns\tdecisions\tchecksum")?;
    let duel = Search::default();
    let peers: [&dyn Agent;2] = [&Simple,&duel];
    let mut passed = [0;3];
    for panel in 0..2 {
        for (i,pool) in POOLS.into_iter().enumerate() {
            for (j,peer) in peers.into_iter().enumerate() {
                let name = peer.name();
                let mut scores = [const { Vec::new() };4];
                for b in 0..BLOCKS {
                    let start = first(panel,i,j,b);
                    let games = draw(start,pool,PAIRS)?;
                    let pairs = collect(&games,actors,peer)?;
                    if pairs.len() != PAIRS { return Err("missing pairs".into()); }
                    let mut hash = Fnv1a::new();
                    let (mut turns, mut decisions) = (0,0);
                    for p in &pairs {
                        write!(rows,"{}",p.seed)?;
                        for [a,b] in p.points { write!(rows,"\t{a}{b}")?; }
                        writeln!(rows)?;
                        for (arm,x) in scores.iter_mut().zip(p.scores()) { arm.push(x); }
                        hash.write(&p.digest);
                        turns += p.turns;
                        decisions += p.decisions;
                    }
                    let last = pairs.last().ok_or("empty block")?.seed;
                    writeln!(blocks,"{panel}\t{pool}\t{name}\t{start}\t{last}\t{PAIRS}\t{}\t{turns}\t{decisions}\t{}",
                        PAIRS*8, hex(&hash.digest()))?;
                    eprintln!("verified {start} {pool} {name}");
                }
                for (k,control) in CONTROLS.into_iter().enumerate() {
                    let label = format!("{panel}/{pool}/{name}/{control}");
                    passed[k] += usize::from(report(&label,&scores[0],&scores[k+1],|_| true,0.,1440.));
                }
            }
        }
    }
    rows.flush()?;
    println!("distinct={} passed={passed:?} controls={CONTROLS:?}", seen.len());
    Ok(passed == [12;3])
}

pub(super) fn run(dir: &Path) -> Result<()> {
    if openings::publish(dir,experiment)? { Ok(()) } else { Err("replication gate failed".into()) }
}

#[test]
fn disjoint_schedules_include_invalid_composition_attempts() {
    let mut starts = Vec::new();
    for panel in 0..2 {
        for pool in 0..3 {
            for peer in 0..2 {
                for block in 0..BLOCKS { starts.push(first(panel,pool,peer,block)); }
            }
        }
    }
    assert_eq!(starts.len(),72);
    assert!(starts.windows(2).all(|x| x[0]+16384 <= x[1]));
    assert!(starts[0]>670793728+16383);
    assert_eq!(starts[71],674070528);
}

#[test]
fn replay_order_and_seats_are_independent_of_chunking() {
    let mut seen = std::collections::HashSet::new();
    let draws = openings::draw(&Teams::gen9ou_sets().unwrap(), &Teams::gen9ou_uniform().unwrap(),
        &mut seen,665190400,"train",5).unwrap();
    let lead = Lead::decode(openings::LEAD).unwrap();
    let epoch = epoch64().unwrap();
    let actors: [&dyn Agent;4] = [&lead,&epoch,&lead,&epoch];
    let rows = collect(&draws,actors,&Simple).unwrap();
    assert_eq!(rows.len(),5);
    for (row,d) in rows.iter().zip(&draws) {
        assert_eq!(*row,play(d,actors,&Simple).unwrap());
        assert_eq!(row.points[..2],row.points[2..]);
    }
    let row = Observation { points:[[1,0],[1,1],[2,1],[2,2]], ..rows.into_iter().next().unwrap() };
    assert_eq!(row.scores(),[0.25,0.5,0.75,1.]);
}

#[test]
fn replay_keeps_the_requested_tera_when_imprison_forces_struggle() {
    let mut seen = std::collections::HashSet::new();
    let draw = openings::draw(&Teams::gen9ou_sets().unwrap(),&Teams::gen9ou_uniform().unwrap(),
        &mut seen,669386385,"hybrid",1).unwrap().pop().unwrap();
    assert_eq!(draw.seed,669386385);
    let epoch = epoch64().unwrap();
    let runner = Runner::new([&Simple,&epoch]);
    let mut game = play_verified(&runner,draw.teams.clone(),draw.seed).unwrap();
    assert_eq!(game.winner,Some(SideId::P1));
    let i = game.decisions.iter().position(|d| d.request==43 && d.side==SideId::P1).unwrap();
    assert_eq!(game.decisions[i].choice,"move 2 terastallize");
    for invalid in ["move 02 terastallize", "move 2 tera", "move 2 terastallize ", "move 2 mega",
                    "move 1 terastallize"] {
        game.decisions[i].choice = invalid.into();
        assert!(runner.run(draw.teams.clone(),draw.seed,Some(&game.decisions)).is_err());
    }
}
