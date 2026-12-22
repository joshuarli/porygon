use super::{play::{Next,after_one}, prior::{Bank, Result, generate, generator}, simple::Simple, trial};
use pikapro::{BattleRng, Request, SideId, Team};
use porygon::{agent::Agent, contract::{Fnv1a, Stream, rng_for}, exchange::Exchange, shard::hex, student::Student};
use std::io::{self,Write};

const PILOT: [u64;3] = [832307200,835584000,838860800];
const N: usize = 512;
const CHECK: u64 = 842137600;
const ATTEMPTS: usize = 256;
const WORLDS: usize = 8;

fn bank(extra: &[(u64,usize)]) -> Result<Bank> {
    let mut windows = vec![(540672000,7),(573440000,7),(606208000,6),(CHECK,8)];
    windows.extend(PILOT.map(|start| (start,N)));
    windows.extend_from_slice(extra);
    trial::through_selection(&windows)
}

fn random(draw: u64,me: SideId) -> BattleRng {
    let stream = if me==SideId::P1 { Stream::AgentP1 } else { Stream::AgentP2 };
    rng_for(draw ^ 0x8ae733ea1427a611,stream)
}

struct World<'a> {
    team: &'a Team,
    seed: u64,
    simple: bool,
}

struct Matches<'a> {
    pool: usize,
    attempts: usize,
    accepted: Vec<World<'a>>,
}

fn players<'a>(me: SideId,actor: &'a dyn Agent,foe: &'a dyn Agent) -> [&'a dyn Agent;2] {
    SideId::BOTH.map(|s| if me==s { actor } else { foe })
}

fn sample<'a>(bank: &'a Bank,policy: &Exchange,me: SideId,own: &Team,expected: &Next,
              mut rng: BattleRng) -> Result<Matches<'a>> {
    let candidates = bank.condition(own,&expected.opening)?.matched;
    let mut matches = Matches { pool:candidates.len(),attempts:0,accepted:Vec::new() };
    if candidates.is_empty() { return Ok(matches); }
    for _ in 0..ATTEMPTS {
        matches.attempts += 1;
        let seed = (u64::from(rng.next_u32())<<32) | u64::from(rng.next_u32());
        let simple = rng.next_u32()&1!=0;
        let foe: &dyn Agent = if simple { &Simple } else { policy };
        let team = *rng_for(seed,Stream::Teams).sample(&candidates);
        let teams = SideId::BOTH.map(|side| if side==me { own.clone() } else { team.clone() });
        if after_one(&teams,seed,players(me,policy,foe),me)?.as_ref()==Some(expected) {
            matches.accepted.push(World { team,seed,simple });
            if matches.accepted.len()==WORLDS { break; }
        }
    }
    Ok(matches)
}

fn kind(view: &Next) -> Result<&'static str> {
    match view.request {
        Request::Move => Ok("move"),
        Request::ForceSwitch { .. } => Ok("switch"),
        _ => Err("invalid second request".into()),
    }
}

pub(super) fn support() -> Result<()> {
    let pool = bank(&[])?;
    let source = generator()?;
    let policy = trial::incumbent()?;
    let student = Student::decode(include_str!("../../tests/fixtures/student32.txt"))?;
    let mut output = io::BufWriter::new(io::stdout().lock());
    let rivals: [&dyn Agent;3] = [&Simple,&policy,&student];
    writeln!(output,"rival\tdraw\tseat\trequest\tmenu\tpool\tattempts\tmatched\tsimple\tdigest").map_err(|e| e.to_string())?;
    for (start,rival) in PILOT.into_iter().zip(rivals) {
        let mut totals = [0;5];
        for draw in start..start+N as u64 {
            let teams = [generate(&source,2*draw)?,generate(&source,2*draw+1)?];
            for me in SideId::BOTH {
                write!(output,"{}\t{draw}\t{me:?}\t",rival.name()).map_err(|e| e.to_string())?;
                let Some(view) = after_one(&teams,draw,players(me,&policy,rival),me)? else {
                    writeln!(output,"skip\t0\t0\t0\t0\t0\t-").map_err(|e| e.to_string())?;
                    continue;
                };
                let data = sample(&pool,&policy,me,&teams[me.index()],&view,random(draw,me))?;
                let mut hash = Fnv1a::new();
                let mut simple = 0;
                for world in &data.accepted {
                    hash.write(&world.seed.to_le_bytes());
                    hash.write(&[u8::from(world.simple)]);
                    for id in super::prior::roster(world.team) { hash.write(&id.to_le_bytes()); }
                    simple += usize::from(world.simple);
                }
                let n = data.accepted.len();
                for (sum,limit) in totals.iter_mut().zip([0,1,2,4,8]) { *sum += usize::from(n>=limit); }
                writeln!(output,"{}\t{}\t{}\t{}\t{n}\t{simple}\t{}",kind(&view)?,view.menu.len(),
                    data.pool,data.attempts,hex(&hash.digest())).map_err(|e| e.to_string())?;
            }
        }
        output.flush().map_err(|e| e.to_string())?;
        eprintln!("{} start={start} pairs={N} eligible_1_2_4_8={totals:?}",rival.name());
    }
    Ok(())
}

#[test]
fn hidden_reserves_cannot_change_the_followup_or_sample() {
    let source = generator().unwrap();
    let mut seen = std::collections::HashSet::new();
    let pool = Bank::build(&source,32,&mut seen).unwrap();
    let policy = trial::incumbent().unwrap();
    for (offset,count) in [(1,8),(2,2),(5,5),(6,6),(7,8)] {
        let draw = CHECK+offset;
        let teams = [generate(&source,2*draw).unwrap(),generate(&source,super::prior::BANK+offset).unwrap()];
        let agents = [&policy as &dyn Agent;2];
        let me = SideId::P1;
        let mut view = after_one(&teams,draw,agents,me).unwrap().unwrap();
        let mut other = teams.clone();
        other[1].sets.swap(2,3);
        other[1].sets[4].moves.swap(0,1);
        let changed = after_one(&other,draw,agents,me).unwrap();
        assert_eq!(changed.as_ref(),Some(&view));
        let samples = |frame: &Next| sample(&pool,&policy,me,&teams[0],frame,random(draw,me)).unwrap()
            .accepted.iter().map(|w| (w.seed,w.simple)).collect::<Vec<_>>();
        let original = samples(&view);
        assert_eq!(original,samples(changed.as_ref().unwrap()));
        assert_eq!(original.len(),count);
        view.menu.pop();
        assert!(samples(&view).is_empty());
    }
}
