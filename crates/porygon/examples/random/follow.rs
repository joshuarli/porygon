use super::{play::{Mode,Cost,Game,intervene,points,resolve,verified},
    prior::{Bank,Opening,Result,generate,generator,opening,through_pilot as bank,
        PILOT, PILOT_PAIRS as N, FOLLOW as START, FOLLOW_PAIRS as PAIRS},rollout::choose,simple::Simple,trial};
use pikapro::{BattleRng, Choice, Request, SideId, SlotAction, Team};
use pikapro_protocol::{Perspective,Renderer,format_choice};
use pikapro_view::{OwnOverlay,PlayerView,PublicTracker};
use porygon::{agent::Agent, contract::{DONOR_REV, Fnv1a, Stream, rng_for, stream_seed}, exchange::Exchange, shard::hex, student::Student};
use std::io::{self,Write};

#[cfg(test)]
use super::prior::CHECK;

const ATTEMPTS: usize = 256;
const WORLDS: usize = 8;

#[derive(Debug,PartialEq,Eq)]
struct Next {
    opening: Opening,
    played: Choice,
    lines: Vec<String>,
    own: OwnOverlay,
    request: Request,
    menu: Vec<SlotAction>,
    base: usize,
}

fn after_one(teams: &[Team;2], draw: u64, agents: [&dyn Agent;2], me: SideId) -> Result<Option<Next>> {
    let mut battle = opening(&teams[0],&teams[1],SideId::P1,stream_seed(draw,Stream::Battle))?;
    let first = Opening::observe(&battle,me)?;
    let mut tracker = PublicTracker::for_format(battle.format());
    let mut tape = Vec::new();
    let rng = [Stream::AgentP1,Stream::AgentP2].map(|s| rng_for(draw,s));
    let mut mode = Mode::Play { first:agents,rest:agents,rng };
    resolve(&mut battle,&mut tracker,&mut mode,1,&mut tape)?;
    if battle.is_over() || battle.request(me)==Request::Wait { return Ok(None); }
    let mut attempts = tape.iter().filter(|a| a.side==me);
    let played = attempts.next().ok_or("no opening action")?;
    if !played.accepted || attempts.next().is_some() { return Ok(None); }
    let own = OwnOverlay::from_request(&battle.request_data(me));
    let shown = pikapro::legal::shown_actions(&battle,me,&own.revealed());
    if shown.slot(0).len()<2 { return Ok(None); }
    let lines = Renderer::new(battle.format(),Perspective::Player(me)).log(battle.events());
    for event in battle.drain_events() { tracker.apply(&event); }
    let Mode::Play { mut rng,.. } = mode else { return Err("expected live prefix".into()); };
    let chosen = agents[me.index()].decide(&PlayerView::new(me,&tracker,&own),&shown,&mut rng[me.index()])
        .ok_or("missing second decision")?;
    let menu = shown.slot(0).to_vec();
    let base = menu.iter().position(|&a| Choice::single(a)==chosen).ok_or("second decision outside menu")?;
    Ok(Some(Next { opening:first, played:played.choice, lines, own, request:shown.request(), menu, base }))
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

const WORKERS: usize = 4;
const MIN_MATCHES: usize = 4;
const HEADER: &str = "rival\tdraw\tseat\trequest\tpool\tattempts\tmatches\tsimple\tmenu\tbase\tfollow\tscores\trollouts\tturns\tdecisions\trefused\tbase_points\tfollow_points\tlive_turns\tlive_decisions\tlive_refused\tdigest\n";

fn second(teams: &[Team;2], draw: u64, me: SideId, policy: &Exchange,
          opponents: [&dyn Agent;2], view: &Next, index: usize) -> Result<Game> {
    let action = Choice::single(view.menu[index]);
    let (game,base) = intervene(teams,draw,me,policy,opponents[1],action,Some(opponents[0]))?;
    if base!=Choice::single(view.menu[view.base]) { return Err("second decision changed".into()); }
    Ok(game)
}

fn evaluate(worlds: &[World<'_>], policy: &Exchange, me: SideId, own: &Team, view: &Next,
            cost: &mut Cost, hash: &mut Fnv1a) -> Result<(usize,Vec<u8>)> {
    if worlds.len()<MIN_MATCHES { return Ok((view.base,Vec::new())); }
    let mut scores = vec![0u8;view.menu.len()];
    for world in worlds {
        let teams = SideId::BOTH.map(|side| if side==me { own.clone() } else { world.team.clone() });
        let first: &dyn Agent = if world.simple { &Simple } else { policy };
        for rival in [&Simple as &dyn Agent,policy] {
            for (i,score) in scores.iter_mut().enumerate() {
                let game = second(&teams,world.seed,me,policy,[first,rival],view,i)?;
                hash.write(&game.digest);
                cost.add(&game);
                *score += points(&game,me);
            }
        }
    }
    Ok((choose(&scores,view.base,worlds.len() as u8),scores))
}

fn row(draw: u64, me: SideId, teams: &[Team;2], bank: &Bank,
       policy: &Exchange, rival: &dyn Agent) -> Result<trial::Row> {
    let agents = players(me,policy,rival);
    let mut hash = Fnv1a::new();
    let mut rollouts = Cost::default();
    let mut live = Cost::default();
    let (data,changed,games) = if let Some(view) = after_one(teams,draw,agents,me)? {
        let own = &teams[me.index()];
        let samples = sample(bank,policy,me,own,&view,random(draw,me))?;
        let (best,scores) = evaluate(&samples.accepted,policy,me,own,&view,&mut rollouts,&mut hash)?;
        let simple = samples.accepted.iter().filter(|w| w.simple).count();
        let menu = view.menu.iter().map(|&a| format_choice(&Choice::single(a),1)).collect::<Vec<_>>().join(",");
        let scores = if scores.is_empty() { "-".into() } else {
            scores.iter().map(u8::to_string).collect::<Vec<_>>().join(",")
        };
        let data = format!("{}\t{}\t{}\t{}\t{simple}\t{menu}\t{}\t{best}\t{scores}",
            kind(&view)?,samples.pool,samples.attempts,samples.accepted.len(),view.base);
        let play = |index| second(teams,draw,me,policy,[rival,rival],&view,index);
        (data,best!=view.base,[play(view.base)?,play(best)?])
    } else {
        ("skip\t0\t0\t0\t0\t-\t-\t-\t-".into(),false,[verified(teams,draw,agents)?,verified(teams,draw,agents)?])
    };
    if !changed && games[0].digest!=games[1].digest { return Err("unchanged games diverged".into()); }
    for game in &games {
        live.add(game);
        hash.write(&game.digest);
    }
    let points = games.each_ref().map(|game| points(game,me));
    let line = format!("{}\t{draw}\t{me:?}\t{data}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        rival.name(),rollouts.games,rollouts.turns,rollouts.decisions,rollouts.refused,points[0],points[1],
        live.turns,live.decisions,live.refused,hex(&hash.digest()));
    Ok(trial::Row { line,points:points.to_vec(),changed:vec![changed],rollouts,live })
}

pub(super) fn run() -> Result<()> {
    let pool = bank(&START.map(|start| (start,PAIRS)))?;
    let policy = trial::incumbent()?;
    let student = Student::decode(include_str!("../../tests/fixtures/student32.txt"))?;
    let rivals: [&dyn Agent;3] = [&Simple,&policy,&student];
    let mut output = io::BufWriter::new(io::stdout().lock());
    let mut id = Fnv1a::new();
    for bytes in [DONOR_REV.as_bytes(), include_bytes!("../../../../Cargo.lock").as_slice(),
                  include_bytes!("../random.rs"),include_bytes!("rollout.rs"),include_bytes!("trial.rs"),
                  include_bytes!("prior.rs"),include_bytes!("play.rs"),include_bytes!("follow.rs"),
                  include_bytes!("../arena/simple.rs"),include_bytes!("../arena/interval.rs"),
                  include_bytes!("../../src/agents.rs"),include_bytes!("../../src/damage.rs"),
                  include_bytes!("../../src/contract.rs"),policy.name().as_bytes(),student.name().as_bytes()] {
        id.write(bytes);
    }
    eprintln!("gen9randombattle-follow-1 policy={} workers={WORKERS}",policy.name());
    output.write_all(HEADER.as_bytes()).map_err(|e| e.to_string())?;
    let mut passed = true;
    for (start,rival) in START.into_iter().zip(rivals) {
        let rows = trial::paired(WORKERS,start,PAIRS,|draw,me,teams| row(draw,me,teams,&pool,&policy,rival))?;
        for r in rows.iter().flatten() {
            id.write(r.line.as_bytes());
            output.write_all(r.line.as_bytes()).map_err(|e| e.to_string())?;
        }
        output.flush().map_err(|e| e.to_string())?;
        eprintln!("rival={} start={start}",rival.name());
        passed &= trial::compare(&["follow"],60.,&[(1,0)],&rows);
    }
    eprintln!("verified={} digest={} passed={passed}",START.len()*PAIRS*4,hex(&id.digest()));
    if !passed { return Err("follow-up screen failed".into()); }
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

#[test]
fn supported_and_abstaining_rows_replay_both_arms() {
    let source = generator().unwrap();
    let bank = Bank::build(&source,32,&mut std::collections::HashSet::new()).unwrap();
    let policy = trial::incumbent().unwrap();
    for (i,matches) in [(1,8),(2,2)] {
        let draw = CHECK+i;
        let teams = [generate(&source,2*draw).unwrap(),generate(&source,super::prior::BANK+i).unwrap()];
        let me = SideId::P1;
        let agents = [&policy as &dyn Agent;2];
        let frame = after_one(&teams,draw,agents,me).unwrap().unwrap();
        let game = second(&teams,draw,me,&policy,[&policy,&policy],&frame,frame.base).unwrap();
        let plain = verified(&teams,draw,agents).unwrap();
        assert_eq!(game.result,plain.result);
        assert_eq!((game.decisions,game.refused),(plain.decisions,plain.refused));
        let r = row(draw,me,&teams,&bank,&policy,&policy).unwrap();
        assert_eq!(r.line.split('\t').count(),HEADER.split('\t').count());
        assert_eq!(r.live.games,2);
        assert_eq!(r.points[0],points(&plain,me));
        if matches<MIN_MATCHES {
            assert_eq!(r.rollouts.games,0);
            assert_eq!(r.points[0],r.points[1]);
            assert_eq!(r.changed,vec![false]);
        } else {
            assert_eq!(r.rollouts.games,2*matches*frame.menu.len());
        }
    }
}

#[test]
fn followup_is_invariant_to_worker_count_and_empty_bank() {
    let bank = Bank::build(&generator().unwrap(),0,&mut std::collections::HashSet::new()).unwrap();
    let policy = trial::incumbent().unwrap();
    let play = |workers| trial::paired(workers,CHECK,8,|draw,me,teams|
        row(draw,me,teams,&bank,&policy,&Simple)).unwrap();
    let a = play(1);
    let b = play(WORKERS);
    for (r,s) in a.iter().flatten().zip(b.iter().flatten()) {
        assert_eq!(r.line,s.line);
        assert_eq!(r.line.split('\t').count(),HEADER.split('\t').count());
        assert_eq!(r.rollouts.games,0);
        assert_eq!(r.points[0],r.points[1]);
    }
    assert!(!trial::compare(&["follow"],60.,&[(1,0)],&a));
}

#[test]
fn next_compares_public_events_and_private_requests() {
    let draw = 842137601;
    let source = super::generator().unwrap();
    let teams = [2*draw,super::prior::BANK+1].map(|k| super::generate(&source,k).unwrap());
    let policy = super::trial::incumbent().unwrap();
    let run = || after_one(&teams,draw,[&policy,&policy],SideId::P1).unwrap().unwrap();
    let frame = run();
    let mut shorter = run();
    assert!(shorter.lines.pop().is_some());
    assert_ne!(shorter,frame);
    let mut private = run();
    private.own.updated = !private.own.updated;
    assert_ne!(private,frame);
}
