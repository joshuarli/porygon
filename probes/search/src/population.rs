use super::{Agent, BattleRng, Choice, Fnv1a, Instant, LegalActions, PlayerView, Projection,
            Request, Teams, hex, pace, read_clock};
use pikapro::{SideId,Team};
use porygon::{Manifest, Runner, Search, Shard, contract::{Stream,stream_seed}, play_verified,
              student::Student, teams::OPPONENT_MASK};
use std::{fs,io::{self,Write},path::Path,sync::Mutex};

use super::arena::{lead,simple};
pub(super) mod completion;
#[path = "../../../crates/porygon/examples/arena/frozen.rs"]
mod frozen;
#[path = "../../../crates/porygon/examples/arena/interval.rs"]
mod interval;
type Result<T> = std::result::Result<T,String>;
const SCHEDULE: &str = "3a0a9e677a667970c330aa9c32e71bab9411fb57ce10bc3baaf19932fc1af8eb";
const CAP: u64 = 250000000;
const SMOKE: usize = 6;
const BLOCKS: usize = 64;
const CELLS: usize = 12;
const POLICY: &str = "reserve-visits:10";
pub(super) const HELP: &str = "Use reserve-visits:N for paced Visits with the frozen Lead48 fallback.
porygon-search population support SCHEDULE
  Measure both five-world samplers on identical Lead48 decisions in the first native panel.
  Example: porygon-search population support schedule.tsv
porygon-search population play SCHEDULE BLOCK
  Run both seats on one reserved block (0..773) and emit the actions and scores to stdout.
  Example: porygon-search population play schedule.tsv 0 > 000.tsv
porygon-search population verify SCHEDULE smoke|trial DIRECTORY
  Replay every selected challenger action and both frozen controls, then recompute the bounds.
  Example: porygon-search population verify schedule.tsv smoke receipts";

pub(super) fn engine(text: &str) -> Result<Projection> {
    let n = text.strip_prefix("reserve-visits:").ok_or(HELP)?;
    let mut engine = Projection::new(pace(n)?)?;
    let agent = lead::Lead::decode(include_str!("../../../crates/porygon/tests/fixtures/lead48.txt"))?;
    let mut identity = Fnv1a::new();
    identity.write(include_bytes!("population.rs"));
    identity.write(agent.name().as_bytes());
    engine.name.push_str(&format!("-reserve-{}",hex(&identity.digest())));
    engine.reserve = Some(agent);
    Ok(engine)
}

struct Block<'a> {
    index: usize,
    panel: &'a str,
    pool: &'a str,
    peer: &'a str,
    seeds: Vec<u64>,
}

fn schedule(text: &str) -> Result<Vec<Block<'_>>> {
    let mut digest = Fnv1a::new();
    digest.write(text.as_bytes());
    if hex(&digest.digest())!=SCHEDULE { return Err("wrong qualification schedule".into()); }
    let mut blocks = Vec::new();
    for (index,line) in text.lines().skip(1).enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        let [panel,pool,peer,number,seeds] = fields.as_slice() else { return Err("bad plan columns".into()) };
        let seeds = seeds.split(',').map(|x| x.parse::<u64>().map_err(|e| e.to_string())).collect::<Result<Vec<_>>>()?;
        let smoke = index<SMOKE;
        let cell = if smoke { index } else { (index-SMOKE)/BLOCKS };
        let n = if smoke { 4 } else if *pool=="sets" { 32 } else { 512 };
        let step = if smoke { 0 } else { (index-SMOKE)%BLOCKS };
        if *panel!=if smoke { "smoke" } else if cell<6 { "a" } else { "b" } ||
            *pool!=["sets","uniform","hybrid"][(cell/2)%3] || *peer!=["simple","duel"][cell%2] ||
            *number!=step.to_string() || seeds.len()!=n || !seeds.windows(2).all(|s| s[0]<s[1]) {
            return Err(format!("bad qualification block {index}"));
        }
        blocks.push(Block { index,panel,pool,peer,seeds });
    }
    if blocks.len()!=SMOKE+CELLS*BLOCKS { return Err("incomplete schedule".into()); }
    Ok(blocks)
}

fn menu(legal: &LegalActions) -> Vec<Choice> {
    if matches!(legal.request(), Request::TeamPreview { bring:6 }) {
        (0..6).map(lead::order).collect()
    } else {
        legal.slot(0).iter().copied().map(Choice::single).collect()
    }
}

#[derive(Default,Clone,Copy)]
struct Work {
    ns: u64,
    peak: u64,
    wall: u64,
    searches: u64,
    backups: u64,
    samples: u64,
    iterations: u64,
}

impl Work {
    fn parse(text: &str) -> Result<Self> {
        let fields = text.split(',').map(|x| x.parse::<u64>().map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>>>()?;
        let [ns,peak,wall,searches,backups,samples,iterations] = fields[..] else { return Err("bad work".into()) };
        Ok(Self { ns,peak,wall,searches,backups,samples,iterations })
    }

    fn encode(self) -> String {
        [self.ns,self.peak,self.wall,self.searches,self.backups,self.samples,self.iterations]
            .map(|x| x.to_string()).join(",")
    }

    fn check(self, choices: usize, calls: usize) -> Result<()> {
        if self.peak>CAP || self.ns<self.peak || self.ns>calls as u64*CAP || choices>calls ||
            self.searches.checked_add(self.backups)!=Some(choices as u64) ||
            self.samples>5*choices as u64 || self.samples<self.searches ||
            self.iterations<1000*self.samples || self.iterations>10000000*self.samples ||
            !self.iterations.is_multiple_of(1000) { return Err("invalid work or ceiling".into()); }
        Ok(())
    }
}

#[derive(Default)]
struct Trace {
    work: Work,
    actions: String,
    choices: usize,
}

struct Controller<'a> {
    engine: &'a Projection,
    record: Option<&'a str>,
    trace: Mutex<Trace>,
}

impl Agent for Controller<'_> {
    fn name(&self) -> &str { self.engine.name() }

    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let mut trace = self.trace.lock().ok()?;
        let options = menu(legal);
        if options.len()>1 { trace.choices += 1; }
        let (index,choice) = if let Some(record) = self.record {
            let i = record.as_bytes().get(trace.actions.len())?.checked_sub(b'A')? as usize;
            (i,*options.get(i)?)
        } else {
            let w = &mut trace.work;
            let wall = Instant::now();
            let start = read_clock(libc::CLOCK_PROCESS_CPUTIME_ID)?;
            let (choice,searched) = self.engine.select(v,legal,rng,|r| {
                w.samples += 1;
                w.iterations += u64::from(r.iteration_count);
            })?;
            let used = read_clock(libc::CLOCK_PROCESS_CPUTIME_ID)?.checked_sub(start)?.as_nanos();
            let ns = u64::try_from(used).ok()?;
            w.ns += ns;
            w.peak = w.peak.max(ns);
            w.wall = w.wall.max(u64::try_from(wall.elapsed().as_nanos()).ok()?);
            if searched { w.searches += 1; }
            else if options.len()>1 { w.backups += 1; }
            (options.iter().position(|&a| a==choice)?,choice)
        };
        if index>=26 { return None; }
        trace.actions.push(char::from(b'A'+index as u8));
        Some(choice)
    }
}

struct Trial {
    actor: Projection,
    epoch: porygon::policy::Policy,
    student: Student,
    sets: Teams,
    uniform: Teams,
    duel: Search,
}

struct Game {
    row: String,
    points: [u8;4],
    work: Work,
    calls: usize,
}

impl Trial {
    fn new() -> Result<Self> {
        let epoch = frozen::epoch64()?;
        let student = Student::decode(include_str!("../../../crates/porygon/tests/fixtures/student32.txt"))?;
        if epoch.name()!=frozen::FINAL ||
            student.name()!="student-89ceade3d16c4ffec545f10b6ecde5bce00f68f97c9ee43c0b89b6d03ec3df62" {
            return Err("wrong frozen control".into());
        }
        Ok(Self { actor:engine(POLICY)?,epoch,student,sets:Teams::gen9ou_sets()?,
            uniform:Teams::gen9ou_uniform()?,duel:Search::default() })
    }

    fn draw(&self, pool: &str, seed: u64) -> Result<Team> {
        match pool {
            "sets" => self.sets.generate(stream_seed(seed,Stream::Teams)),
            "uniform" => self.uniform.generate(stream_seed(seed,Stream::Teams)),
            "hybrid" => frozen::compose(&self.sets,&self.uniform,seed)?.ok_or("invalid composition".into()),
            _ => Err("unknown source".into()),
        }
    }

    fn header(&self, block: &Block<'_>) -> String {
        let mut id = Fnv1a::new();
        id.write(include_bytes!("population.rs"));
        id.write(include_bytes!("../../../crates/porygon/examples/arena/simple.rs"));
        id.write(include_bytes!("../../../crates/porygon/examples/arena/frozen.rs"));
        id.write(include_bytes!("../../../crates/porygon/examples/arena/interval.rs"));
        format!("population-1\t{SCHEDULE}\t{}\t{}\t{}\t{}\t{}\t{}",
            block.index,block.panel,block.pool,block.peer,self.actor.name(),hex(&id.digest()))
    }

    fn game(&self, block: &Block<'_>, seed: u64, me: SideId, teams: &[Team;2],
            expected: Option<&str>) -> Result<Game> {
        let rival: &dyn Agent = match block.peer {
            "simple" => &simple::Simple,
            "duel" => &self.duel,
            _ => return Err("unknown peer".into()),
        };
        let mut trace = Trace::default();
        let record = if let Some(line) = expected {
            let fields: Vec<_> = line.split('\t').collect();
            if fields.len()!=9 { return Err("bad columns".into()); }
            trace.work = Work::parse(fields[6])?;
            Some(fields[7])
        } else { None };
        let candidate = Controller { engine:&self.actor,record,trace:Mutex::new(trace) };
        let actors: [&dyn Agent;4] = [&candidate,&self.epoch,&self.student,self.actor.reserve.as_ref().ok_or("no reserve")?];
        let mut digest = Fnv1a::new();
        let mut points = [0;4];
        let mut candidate_game = None;
        for (i,hero) in actors.into_iter().enumerate() {
            let agents = SideId::BOTH.map(|side| if side==me { hero } else { rival });
            let game = play_verified(&Runner::new(agents),teams.clone(),seed)
                .map_err(|e| format!("{} {seed} {me:?} {}: {e}",block.index,hero.name()))?;
            points[i] = game.winner.map_or(1,|s| 2*u8::from(s==me));
            let label = format!("{}/{}/{me:?}",hero.name(),rival.name());
            let manifest = Manifest::gen9ou(format!("population:{}",block.pool),label);
            let tape = Shard::new(&manifest,seed,false,game.outcome,game.turns,game.decisions);
            digest.write(&tape.encode());
            if i==0 { candidate_game = Some(tape); }
            else if i==3 && candidate.trace.lock().map_err(|_| "missing trace")?.work.searches==0 &&
                candidate_game.as_ref().is_none_or(|other| other.decisions!=tape.decisions || other.outcome!=tape.outcome) {
                return Err(format!("fallback drift at {seed} {me:?}"));
            }
        }
        let trace = candidate.trace.into_inner().map_err(|_| "missing trace")?;
        trace.work.check(trace.choices,trace.actions.len())?;
        let row = format!("{seed}\t{me:?}\t{}\t{}\t{}",points.map(|p| p.to_string()).join("\t"),
            trace.work.encode(),trace.actions);
        digest.write(row.as_bytes());
        let row = format!("{row}\t{}",hex(&digest.digest()));
        if expected.is_some_and(|line| row!=line) { return Err(format!("receipt drift at {seed} {me:?}")); }
        Ok(Game { row,points,work:trace.work,calls:trace.actions.len() })
    }

    fn play(&self, block: &Block<'_>, mut out: impl Write) -> Result<()> {
        writeln!(out,"{}",self.header(block)).map_err(|e| e.to_string())?;
        for &seed in &block.seeds {
            let teams = [self.draw(block.pool,seed)?,self.draw(block.pool,seed ^ OPPONENT_MASK)?];
            for me in SideId::BOTH {
                let result = self.game(block,seed,me,&teams,None)?;
                writeln!(out,"{}",result.row).map_err(|e| e.to_string())?;
            }
        }
        out.flush().map_err(|e| e.to_string())
    }

    fn verify(&self, block: &Block<'_>, text: &str, totals: &mut Totals) -> Result<()> {
        let mut lines = text.lines();
        if lines.next()!=Some(self.header(block).as_str()) { return Err(format!("wrong block {}",block.index)); }
        for &seed in &block.seeds {
            let teams = [self.draw(block.pool,seed)?,self.draw(block.pool,seed ^ OPPONENT_MASK)?];
            let mut points = [0;4];
            for me in SideId::BOTH {
                let row = lines.next().ok_or("incomplete trial")?;
                let game = self.game(block,seed,me,&teams,Some(row))?;
                for (score,p) in points.iter_mut().zip(game.points) { *score += p; }
                totals.include(&game);
            }
            for (score,p) in totals.points.iter_mut().zip(points) { *score += usize::from(p); }
            for i in 0..3 { totals.hist[i][usize::from(4+points[0]-points[i+1])] += 1; }
        }
        if lines.next().is_some() { return Err("extra records".into()); }
        Ok(())
    }
}

#[derive(Default)]
struct Totals {
    work: Work,
    calls: usize,
    searched_games: usize,
    points: [usize;4],
    hist: [[usize;9];3],
}

impl Totals {
    fn include(&mut self, game: &Game) {
        self.calls += game.calls;
        self.searched_games += usize::from(game.work.searches>0);
        self.work.ns += game.work.ns;
        self.work.peak = self.work.peak.max(game.work.peak);
        self.work.wall = self.work.wall.max(game.work.wall);
        self.work.searches += game.work.searches;
        self.work.backups += game.work.backups;
        self.work.samples += game.work.samples;
        self.work.iterations += game.work.iterations;
    }

    fn report(&self, block: &Block<'_>) -> [usize;3] {
        let pairs = self.hist[0].iter().sum::<usize>();
        let name = format!("{}/{}/{}",block.panel,block.pool,block.peer);
        println!("{name} pairs={pairs} half_points={:?} calls={} games_with_search={} work={}",
            self.points,self.calls,self.searched_games,self.work.encode());
        std::array::from_fn(|i| {
            let gain = (self.points[0] as f64-self.points[i+1] as f64)/(4.*pairs as f64);
            let lower = interval::lower_at(&self.hist[i],760.);
            println!("{name} vs {} delta={gain:.8} lower={lower:.8} hist={:?}",
                ["epoch64","student32","lead48"][i],self.hist[i]);
            usize::from(lower>0.)
        })
    }
}

fn verify(trial: &Trial, plan: &[Block<'_>], mode: &str, root: &Path) -> Result<()> {
    let (blocks,width) = match mode {
        "smoke" => (&plan[..SMOKE],1),
        "trial" => (&plan[SMOKE..],BLOCKS),
        _ => return Err(HELP.into()),
    };
    let mut passed = [0;3];
    for cell in blocks.chunks_exact(width) {
        let mut totals = Totals::default();
        for block in cell {
            let file = root.join(format!("{:03}.tsv",block.index));
            let text = fs::read_to_string(&file).map_err(|e| format!("{file:?}: {e}"))?;
            trial.verify(block,&text,&mut totals)?;
        }
        for (n,ok) in passed.iter_mut().zip(totals.report(&cell[0])) { *n += ok; }
    }
    println!("blocks={} passed={passed:?}",blocks.len());
    if mode=="trial" && passed[..2]!=[CELLS;2] { return Err("native replication failed".into()); }
    Ok(())
}

pub(super) fn run(args: &[String]) -> Result<()> {
    let [cmd,path,rest @ ..] = args else { return Err(HELP.into()); };
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let blocks = schedule(&text)?;
    let trial = Trial::new()?;
    match (cmd.as_str(),rest) {
        ("support",[]) => completion::audit(&trial,&blocks,io::stdout().lock()),
        ("play",[number]) => {
            let index = number.parse::<usize>().map_err(|_| HELP)?;
            let block = blocks.get(index).ok_or("unknown block")?;
            trial.play(block,io::stdout().lock())
        }
        ("verify",[mode,root]) => verify(&trial,&blocks,mode,Path::new(root)),
        _ => Err(HELP.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitted_reserve_preserves_both_seats_and_rejects_changed_records() {
        let trial = Trial::new().unwrap();
        let block = Block { index:2,panel:"smoke",pool:"uniform",peer:"simple",seeds:vec![766771200+8*32768] };
        let mut bytes = Vec::new();
        trial.play(&block,&mut bytes).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let mut totals = Totals::default();
        trial.verify(&block,&text,&mut totals).unwrap();
        assert!(totals.work.backups>0);
        assert_eq!(totals.work.searches,0);
        assert_eq!(totals.points[0],totals.points[3]);
        assert_eq!(totals.hist[2][4],1);
        let verify = |text: &str| trial.verify(&block,text,&mut Totals::default());
        let lines: Vec<_> = text.lines().collect();
        assert!(verify(&lines[..2].join("\n")).is_err());
        assert!(verify(&(text.clone()+lines[1])).is_err());
        for i in [0,1,2,5,6,7,8] {
            let mut fields: Vec<_> = lines[1].split('\t').collect();
            fields[i] = if i==7 { "Z" } else { "invalid" };
            assert!(verify(&format!("{}\n{}\n{}",lines[0],fields.join("\t"),lines[2])).is_err());
        }
    }

    #[test]
    fn different_work_and_receipt_versions_fail_closed() {
        let work = Work { ns:250000000,peak:CAP,wall:400000000,searches:1,backups:2,samples:5,iterations:19000 };
        assert!(work.check(3,4).is_ok());
        assert!(Work { samples:0,..work }.check(3,4).is_err());
        assert!(Work { iterations:19001,..work }.check(3,4).is_err());
        assert!(Work { peak:CAP+1,ns:CAP+1,..work }.check(3,4).is_err());
        assert!(work.check(4,4).is_err());
        assert!(schedule("wrong").is_err());
        assert!(engine("reserve-visits:31").is_err());
        assert!(engine("paced-visits:10").is_err());
    }
}
