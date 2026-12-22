use super::{Agent, BattleRng, Choice, Fnv1a, PlayerView, Projection, State, conditions, field,
            hex, map, party, read_clock, arena::simple, distill::replies::live::guarded};
use pikapro::{SideId,Team};
use pikapro_teams::TeamGenerator;
use pikapro_view::OwnOverlay;
use porygon::{contract::{DONOR_REV,Stream,rng_for,stream_seed}, exchange::Exchange, student::Student};
use std::{collections::HashSet,fs,io::{self,Write},path::Path};

#[path = "../../../crates/porygon/examples/random/play.rs"]
mod play;
#[path = "../../../crates/porygon/examples/random/prior.rs"]
mod prior;
#[path = "../../../crates/porygon/examples/arena/interval.rs"]
mod interval;
pub(super) mod matches;
use prior::{Bank,Opening,Result,Root,generate,generator,opening};
use play::{Cost,intervene,points};

pub(super) const HELP: &str = "porygon-search random-open reserve
  Reject repeated Random Battle rosters across the prior, old screens and new windows.
porygon-search random-open play STAGE BATCHES BLOCK
  Write both seats of one block to stdout. STAGE is smoke, calibration, confirmation or trial.
  Compare Exchange48, guarded Visits 11 and the guarded fitted reply policy with BATCHES fixed work.
porygon-search random-open verify STAGE BATCHES DIRECTORY
  Check all NNN.tsv files, replay the recorded decisions and report paired bounds and process CPU.
  Example: porygon-search random-open play smoke 6 0 > 000.tsv";

const WORLDS: usize = 5;
const CAP: u64 = 250_000_000;
const WINDOWS: [(&str,u64,usize);6] = [
    ("smoke",871628800,8), ("calibration",874905600,512), ("confirmation",878182400,512),
    ("trial",881459200,32768), ("trial",884736000,32768), ("trial",888012800,32768),
];
const HEADER: &str = "draw\tseat\tpool\tmatches\tworlds\tstates\tcommon_ns\tvisits_ns\tfit_ns\tvisits_work\tfit_work\tbase\tvisits\tfit\tbase_points\tvisits_points\tfit_points\tturns\tdecisions\trefused\tdigest";

fn reserve() -> Result<()> {
    let mut windows = prior::FOLLOW.map(|start| (start,prior::FOLLOW_PAIRS)).to_vec();
    windows.extend(WINDOWS.map(|(_,start,n)| (start,n)));
    prior::through_pilot(&windows)?;
    Ok(())
}

fn clock() -> Result<u64> {
    read_clock(libc::CLOCK_PROCESS_CPUTIME_ID)
        .and_then(|v| v.as_nanos().try_into().ok()).ok_or_else(|| "process clock unavailable".into())
}

fn elapsed(start: u64) -> Result<u64> {
    clock()?.checked_sub(start).ok_or_else(|| "process clock went backwards".into())
}

fn project(root: &Root, reply: &OwnOverlay) -> Option<State> {
    let mut state = State::default();
    party(&mut state.side_one,&root.overlay)?;
    party(&mut state.side_two,reply)?;
    let v = PlayerView::new(root.me,&root.tracker,&root.overlay);
    conditions(&mut state.side_one,v.my_side());
    conditions(&mut state.side_two,v.foe_side());
    field(&mut state,&v)?;
    state.set_conditional_mechanics();
    Some(state)
}

struct Plan {
    pool: usize,
    matches: usize,
    worlds: Vec<State>,
    base: usize,
}

fn stream(me: SideId) -> Stream {
    if me==SideId::P1 { Stream::AgentP1 } else { Stream::AgentP2 }
}

fn prepare(bank: &Bank, base: &Exchange, own: &Team, root: &Root, draw: u64) -> Result<Plan> {
    let v = PlayerView::new(root.me,&root.tracker,&root.overlay);
    let action = base.decide(&v,&root.menu,&mut rng_for(draw,stream(root.me))).ok_or("missing incumbent")?;
    let base = root.menu.slot(0).iter().position(|&a| Choice::single(a)==action).ok_or("incumbent outside menu")?;
    let proposals = bank.condition(own,&root.observed)?;
    let mut plan = Plan { pool:proposals.number.len(), matches:proposals.matched.len(),
                          worlds:Vec::with_capacity(WORLDS), base };
    if plan.matches==0 { return Ok(plan); }
    let mut rng = rng_for(draw ^ 0x2454d2ce6a6e74be,stream(root.me));
    for _ in 0..32 {
        let foe = *rng.sample(&proposals.matched);
        let seed = u64::from(rng.next_u32())<<32 | u64::from(rng.next_u32());
        let battle = opening(own,foe,root.me,seed)?;
        let seen = Opening::observe(&battle,root.me)?;
        if !root.observed.same_lead(&seen) { return Err("sample changed visible lead".into()); }
        if seen!=root.observed { continue; }
        let (_,shown) = prior::shown(&battle,root.me);
        if shown.slot(0)!=root.menu.slot(0) { continue; }
        let reply = OwnOverlay::from_request(&battle.request_data(root.me.foe()));
        let Some(state) = project(root,&reply) else { break; };
        plan.worlds.push(state);
        if plan.worlds.len()==WORLDS { break; }
    }
    Ok(plan)
}

fn state_id(plan: &Plan) -> String {
    let mut id = Fnv1a::new();
    for world in &plan.worlds {
        id.write(world.serialize().as_bytes());
        id.write(b"\n");
    }
    hex(&id.digest())
}

#[derive(Clone,Copy,Default,Debug)]
struct Decision {
    cpu: u64,
    iterations: u64,
    index: usize,
}

fn decide(engine: &Projection, plan: &Plan, root: &Root, rng: &mut BattleRng) -> Result<Decision> {
    let start = clock()?;
    let mut outcome = Decision { index:plan.base,..Decision::default() };
    if plan.worlds.len()==WORLDS {
        let view = PlayerView::new(root.me,&root.tracker,&root.overlay);
        let scores = engine.rank_from(&view,&root.menu,rng,
            |r| outcome.iterations += u64::from(r.iteration_count),None,
            |_,i| plan.worlds.get(i).cloned());
        if let Some(best) = scores.as_ref().and_then(|s| s.iter().max_by(|a,b| a.1.total_cmp(&b.1))) {
            let action = map(best.0,&root.menu).ok_or("search outside menu")?;
            outcome.index = root.menu.slot(0).iter().position(|&a| Choice::single(a)==action)
                .ok_or("unmapped opening action")?;
        }
    }
    outcome.cpu = elapsed(start)?;
    Ok(outcome)
}

struct Screen<P=Bank> {
    source: TeamGenerator,
    bank: P,
    base: Exchange,
    visits: Projection,
    fit: Projection,
    student: Student,
}

impl Screen {
    fn new(batches: &str, bank_size: usize) -> Result<Self> {
        let source = generator()?;
        let bank = Bank::build(&source,bank_size,&mut HashSet::new())?;
        Self::with_prior(batches,source,bank)
    }
}

impl<P> Screen<P> {
    fn with_prior(batches: &str, source: TeamGenerator, bank: P) -> Result<Self> {
        Ok(Self { source, bank, base:Exchange::decode(include_str!("../../../crates/porygon/tests/fixtures/exchange48.txt"))?,
            visits:guarded("guarded-paced-visits:11")?,
            fit:guarded(&format!("guarded-fitted-replies:{batches}"))?,
            student:Student::decode(include_str!("../../../crates/porygon/tests/fixtures/student32.txt"))? })
    }

    fn rival(&self,index: usize) -> &dyn Agent {
        match index {
            3 => &simple::Simple,
            5 => &self.student,
            _ => &self.base,
        }
    }

    fn label(&self, rival: &dyn Agent) -> String {
        let mut id = Fnv1a::new();
        for bytes in [DONOR_REV.as_bytes(),include_bytes!("random.rs"),
            include_bytes!("../../../crates/porygon/examples/random/prior.rs"),
            include_bytes!("../../../crates/porygon/examples/random/play.rs"),
            include_bytes!("../../../crates/porygon/examples/arena/simple.rs"),
            include_bytes!("../../../crates/porygon/examples/arena/interval.rs"),
            self.base.name().as_bytes(),self.visits.name().as_bytes(),self.fit.name().as_bytes(),rival.name().as_bytes()] {
            id.write(bytes);
        }
        format!("gen9randombattle-search-1\t{}\t{}\n{HEADER}\n",hex(&id.digest()),rival.name())
    }

}

impl Screen {
    fn row(&self, teams: &[Team;2], draw: u64, me: SideId, rival: &dyn Agent, saved: Option<&str>) -> Result<Row> {
        let start = clock()?;
        let battle = opening(&teams[0],&teams[1],SideId::P1,stream_seed(draw,Stream::Battle))?;
        let root = Root::capture(&battle,me)?;
        let plan = prepare(&self.bank,&self.base,&teams[me.index()],&root,draw)?;
        let (common,visits,fit) = match saved {
            Some(line) => record(line)?,
            None => {
                let common = elapsed(start)?;
                let rng = rng_for(draw,stream(me));
                let play = |agent| decide(agent,&plan,&root,&mut rng.clone());
                let (a,b) = if draw.is_multiple_of(2)==(me==SideId::P1) {
                    (play(&self.visits)?,play(&self.fit)?)
                } else {
                    let b = play(&self.fit)?;
                    (play(&self.visits)?,b)
                };
                (common,a,b)
            }
        };
        let supported = plan.worlds.len()==WORLDS;
        for d in [visits,fit] {
            if common==0 || common>CAP || d.cpu>CAP-common || (d.cpu==0 && d.iterations!=0) ||
                d.iterations>2*WORLDS as u64*u64::from(u32::MAX) || !d.iterations.is_multiple_of(100) ||
                (d.iterations==0 && d.index!=plan.base) || (!supported && d.iterations!=0) {
                return Err(format!("invalid planning work at {draw} {me:?}: {common} {d:?}"));
            }
        }
        let actions = [plan.base,visits.index,fit.index];
        let mut score = [0;3];
        let mut tapes = [[0;32];3];
        let mut cost = Cost::default();
        let mut id = Fnv1a::new();
        for (i,k) in actions.into_iter().enumerate() {
            let action = Choice::single(*root.menu.slot(0).get(k).ok_or("invalid saved action")?);
            let (game,incumbent) = intervene(teams,draw,me,&self.base,rival,action,None)?;
            if incumbent!=Choice::single(root.menu.slot(0)[plan.base]) { return Err("incumbent drift".into()); }
            if (0..i).any(|j| actions[j]==k && tapes[j]!=game.digest) { return Err("same action drift".into()); }
            id.write(&game.digest);
            tapes[i] = game.digest;
            score[i] = points(&game,me);
            cost.add(&game);
        }
        let line = format!("{draw}\t{me:?}\t{}\t{}\t{}\t{}\t{common}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            plan.pool,plan.matches,plan.worlds.len(),state_id(&plan),visits.cpu,fit.cpu,visits.iterations,fit.iterations,
            plan.base,visits.index,fit.index,score[0],score[1],score[2],cost.turns,cost.decisions,cost.refused,hex(&id.digest()));
        if saved.is_some_and(|s| line!=s) { return Err(format!("row differs at {draw} {me:?}")); }
        Ok(Row { line,score,actions,common,work:[visits,fit],cost,supported })
    }

    fn block(&self, start: u64, n: usize, rival: &dyn Agent, input: Option<&str>, stats: &mut Stats) -> Result<()> {
        let label = self.label(rival);
        let mut lines = match input {
            Some(data) => Some(data.strip_prefix(&label).ok_or("changed opening identity")?.lines()),
            None => { print!("{label}"); None }
        };
        for draw in start..start+n as u64 {
            let teams = [generate(&self.source,draw*2)?,generate(&self.source,draw*2+1)?];
            let mut pair = [0;3];
            for me in SideId::BOTH {
                let saved = lines.as_mut().map(|rows| rows.next().ok_or("missing opening")).transpose()?;
                let row = self.row(&teams,draw,me,rival,saved)?;
                if input.is_none() { println!("{}",row.line); }
                for i in 0..3 { pair[i]+=usize::from(row.score[i]); }
                stats.add(row);
            }
            for i in 0..2 { stats.hist[i][4+pair[2]-pair[i]]+=1; }
        }
        if lines.is_some_and(|mut r| r.next().is_some()) { return Err("extra opening".into()); }
        Ok(())
    }
}

struct Row {
    line: String,
    score: [u8;3],
    actions: [usize;3],
    common: u64,
    work: [Decision;2],
    cost: Cost,
    supported: bool,
}

fn record(line: &str) -> Result<(u64,Decision,Decision)> {
    let mut values = line.split('\t').skip(6).take(8);
    let mut next = || values.next().and_then(|s| s.parse().ok()).ok_or("expected planning record");
    let common = next()?;
    let cpu = [next()?,next()?];
    let iterations = [next()?,next()?];
    next()?;
    let mut arm = |i:usize| -> Result<Decision> {
        Ok(Decision { cpu:cpu[i],iterations:iterations[i],index:next()?.try_into().map_err(|_|"index overflow")? })
    };
    Ok((common,arm(0)?,arm(1)?))
}

#[derive(Default)]
struct Stats {
    hist: [[usize;9];2],
    totals: [usize;3],
    different: [usize;3],
    common: u64,
    cpu: [u64;2],
    peak: [u64;2],
    iterations: [u64;2],
    zero: [usize;2],
    cost: Cost,
    supported: usize,
}

impl Stats {
    fn add(&mut self, row: Row) {
        for i in 0..3 {
            self.totals[i]+=usize::from(row.score[i]);
            self.different[i]+=usize::from(row.actions[i]!=row.actions[(i+1)%3]);
        }
        self.common+=row.common;
        self.supported+=usize::from(row.supported);
        for (i,d) in row.work.into_iter().enumerate() {
            self.cpu[i]+=d.cpu;
            self.peak[i]=self.peak[i].max(d.cpu+row.common);
            self.iterations[i]+=d.iterations;
            self.zero[i]+=usize::from(d.iterations==0);
        }
        self.cost.games+=row.cost.games;
        self.cost.turns+=row.cost.turns;
        self.cost.decisions+=row.cost.decisions;
        self.cost.refused+=row.cost.refused;
    }

    fn report(&self, name: &str, start: u64, n: usize, stage: &str) -> bool {
        let [a,b] = self.cpu.map(|ns| ns+self.common);
        let matched = a>0 && a.abs_diff(b)*20<=a;
        println!("{name} start={start} pairs={n} supported={} points={:?} changed_01_12_20={:?} {:?}",
                 self.supported,self.totals,self.different,self.cost);
        println!("common_ns={} cpu_ns={:?} peak_ns={:?} work={:?} no_work={:?} matched={matched}",
                 self.common,[a,b],self.peak,self.iterations,self.zero);
        let mut won = true;
        for (i,hist) in self.hist.iter().enumerate() {
            let gain = (self.totals[2] as f64-self.totals[i] as f64)/(4*n) as f64;
            let lower = interval::lower_at(hist,120.);
            println!("fit vs {} gain={gain:.8} lower={lower:.8} hist={hist:?}",["exchange48","visits"][i]);
            won &= lower>0.;
        }
        self.supported>0 && self.iterations.iter().all(|&n| n>0) &&
            (stage=="smoke" || (matched && (stage!="trial" || won)))
    }
}

fn blocks(stage: &str) -> impl Iterator<Item=(usize,u64,usize)> + '_ {
    WINDOWS.into_iter().enumerate().filter(move |(_,w)| w.0==stage).flat_map(|(index,(_,first,n))| {
        (0..n).step_by(1024).map(move |offset| (index,first+offset as u64,(n-offset).min(1024)))
    })
}

pub(super) fn run(args: &[String]) -> Result<()> {
    if matches!(args,[one] if one=="reserve") { return reserve(); }
    let [action,stage,work,target] = args else { return Err(HELP.into()); };
    if action=="play" {
        let id = target.parse::<usize>().map_err(|_| HELP)?;
        let (index,start,n) = blocks(stage).nth(id).ok_or(HELP)?;
        let screen = Screen::new(work,prior::COUNT)?;
        screen.block(start,n,screen.rival(index),None,&mut Stats::default())?;
        return io::stdout().flush().map_err(|e|e.to_string());
    }
    if action!="verify" || blocks(stage).next().is_none() { return Err(HELP.into()); }
    let screen = Screen::new(work,prior::COUNT)?;
    let mut passed = true;
    let mut stats = Stats::default();
    for (id,(index,start,n)) in blocks(stage).enumerate() {
        let rival = screen.rival(index);
        let path = Path::new(target).join(format!("{id:03}.tsv"));
        let saved = fs::read_to_string(&path).map_err(|e|format!("{}: {e}",path.display()))?;
        screen.block(start,n,rival,Some(&saved),&mut stats)?;
        let (_,first,count) = WINDOWS[index];
        if start+n as u64==first+count as u64 {
            passed &= stats.report(rival.name(),first,count,stage);
            stats = Stats::default();
        }
    }
    if passed { Ok(()) } else { Err("Random Battle opening screen failed".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small(count: usize) -> (Screen,[Team;2]) {
        let screen = Screen::new("6",count).unwrap();
        let teams = [540672000,prior::BANK].map(|k| generate(&screen.source,k).unwrap());
        (screen,teams)
    }

    #[test]
    fn select_only_one_block_for_collection_even_after_a_rival_change() {
        let windows = blocks("trial").collect::<Vec<_>>();
        assert_eq!(windows.len(),96);
        for (i,first) in [881459200,884736000,888012800].into_iter().enumerate() {
            for k in 0..32 {
                assert_eq!(windows[i*32+k],(i+3,first+1024*k as u64,1024));
            }
        }
        assert_eq!(blocks("smoke").collect::<Vec<_>>(),[(0,871628800,8)]);
        assert_eq!(blocks("calibration").collect::<Vec<_>>(),[(1,874905600,512)]);
        assert_eq!(blocks("confirmation").collect::<Vec<_>>(),[(2,878182400,512)]);
        for bad in ["bad","trial"] { assert_eq!(blocks(bad).nth(96),None); }
    }

    #[test]
    fn only_the_observation_can_select_synthetic_teams() {
        let (screen,[own,foe]) = small(64);
        let mut altered = foe.clone();
        altered.sets.swap(2,4);
        altered.sets[0].moves.swap(0,1);
        for me in SideId::BOTH {
            let plan = |other,seed| {
                let root = Root::capture(&opening(&own,other,me,seed).unwrap(),me).unwrap();
                prepare(&screen.bank,&screen.base,&own,&root,871628800).unwrap()
            };
            let a = plan(&foe,17);
            let b = plan(&altered,29);
            assert_eq!(a.worlds.len(),WORLDS);
            assert_eq!((a.base,a.pool,a.matches,state_id(&a)),(b.base,b.pool,b.matches,state_id(&b)));
        }
    }

    #[test]
    fn replay_requires_legal_openings_and_a_bounded_ledger() {
        if !crate::tests::isolated_process() { return; }
        for count in [0,64] {
            let (screen,teams) = small(count);
            let play = |record| screen.row(&teams,871628800,SideId::P1,&simple::Simple,record);
            let row = play(None).unwrap();
            assert_eq!(row.supported,count>0);
            if count==0 {
                assert_eq!(row.actions,[row.actions[0];3]);
                assert_eq!(row.score,[row.score[0];3]);
            } else {
                assert!(row.work.iter().all(|d| d.iterations>0));
            }
            assert_eq!(play(Some(&row.line)).unwrap().line,row.line);
            for (i,value) in [(0,"1"),(5,"bad"),(6,"250000001"),(8,"250000001"),(9,"7"),(12,"99"),(14,"3"),(20,"bad")] {
                let mut fields = row.line.split('\t').collect::<Vec<_>>();
                fields[i] = value;
                let saved = fields.join("\t");
                assert!(screen.row(&teams,871628800,SideId::P1,&simple::Simple,Some(&saved)).is_err());
            }
        }
    }
}
