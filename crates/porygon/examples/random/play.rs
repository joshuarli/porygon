use super::prior::{Opening, Result, opening};
use pikapro::{Battle, BattleResult, BattleRng, Choice, Progress, Request, SideId, SlotAction, Team};
use pikapro_protocol::{Perspective, Renderer, format_choice};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker, Unavailable};
use porygon::{agent::Agent, contract::{Fnv1a, Stream, rng_for, stream_seed}, engine::MAX_REQUESTS};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Action {
    request: u32,
    side: SideId,
    choice: Choice,
    accepted: bool,
}

enum Mode<'a> {
    Play { first: [&'a dyn Agent;2], rest: [&'a dyn Agent;2], rng: [BattleRng;2] },
    Replay(&'a [Action]),
}

fn resolve(battle: &mut Battle, tracker: &mut PublicTracker, mode: &mut Mode<'_>, request: u32,
           tape: &mut Vec<Action>) -> Result<()> {
    for event in battle.drain_events() { tracker.apply(&event); }
    let pending = SideId::BOTH.map(|s| battle.request(s) != Request::Wait);
    let mut left = pending.iter().filter(|&&x| x).count();
    if left == 0 { return Err("empty request".into()); }
    for side in SideId::BOTH.into_iter().filter(|s| pending[s.index()]) {
        let mut own = OwnOverlay::from_request(&battle.request_data(side));
        let mut tries = 0;
        loop {
            tries += 1;
            if tries > 8 { return Err("unavailable action retry limit".into()); }
            let shown = pikapro::legal::shown_actions(battle, side, &own.revealed());
            let choice = match &mut *mode {
                Mode::Play { first,rest,rng } => {
                    let agents = if request==1 { first } else { rest };
                    agents[side.index()].decide(&PlayerView::new(side, tracker, &own), &shown,
                        &mut rng[side.index()]).ok_or("empty decision")?
                }
                Mode::Replay(entries) => entries.get(tape.len()).ok_or("short tape")?.choice,
            };
            if !shown.is_legal(&choice) { return Err("action outside shown menu".into()); }
            let accepted = battle.legal_actions(side).is_legal(&choice);
            let entry = Action { request, side, choice, accepted };
            if let Mode::Replay(entries) = &*mode
                && entries[tape.len()] != entry {
                return Err("request, seat or refusal differs on replay".into());
            }
            tape.push(entry);
            if accepted {
                left -= 1;
                let progress = battle.submit(side, choice).map_err(|e| format!("submit: {e:?}"))?;
                let expected = if left == 0 { Progress::Resolved } else { Progress::Waiting };
                if progress != expected { return Err("unexpected progress".into()); }
                break;
            }
            let Choice::Actions(actions) = choice else { return Err("unexpected preview".into()) };
            let hidden = match actions[0] {
                SlotAction::Switch(_) => Unavailable::Switch,
                SlotAction::Move { index, .. } => Unavailable::Move { index },
                SlotAction::Pass => return Err("illegal pass".into()),
            };
            if !own.reject(battle, 0, hidden) { return Err("no new restriction".into()); }
        }
    }
    Ok(())
}

fn play(mut battle: Battle, mut mode: Mode<'_>) -> Result<(BattleResult, Vec<Action>)> {
    if battle.format().id != "gen9randombattle" || battle.turn() != 1 {
        return Err("expected a Random Battle opening".into());
    }
    let mut tracker = PublicTracker::for_format(battle.format());
    let mut tape = Vec::new();
    for request in 1..=MAX_REQUESTS {
        resolve(&mut battle,&mut tracker,&mut mode,request,&mut tape)?;
        if let Some(result) = battle.result() {
            if matches!(mode, Mode::Replay(entries) if tape.len() != entries.len()) {
                return Err("trailing actions".into());
            }
            return Ok((result, tape));
        }
    }
    Err("request cap exceeded".into())
}

#[derive(Debug,PartialEq,Eq)]
pub(super) struct Next {
    pub(super) opening: Opening,
    played: Choice,
    lines: Vec<String>,
    own: OwnOverlay,
    pub(super) request: Request,
    pub(super) menu: Vec<SlotAction>,
    pub(super) base: usize,
}

pub(super) fn after_one(teams: &[Team;2], draw: u64, agents: [&dyn Agent;2], me: SideId) -> Result<Option<Next>> {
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

pub(super) struct Game {
    pub(super) result: BattleResult,
    pub(super) decisions: usize,
    pub(super) refused: usize,
    pub(super) digest: [u8; 32],
}

pub(super) fn verified(teams: &[Team;2], draw: u64, agents: [&dyn Agent;2]) -> Result<Game> {
    verified_from(teams,draw,agents,agents)
}

pub(super) fn verified_from(teams: &[Team;2], draw: u64, first: [&dyn Agent;2],
                            agents: [&dyn Agent;2]) -> Result<Game> {
    let start = || opening(&teams[0], &teams[1], SideId::P1, stream_seed(draw, Stream::Battle));
    let rngs = [Stream::AgentP1, Stream::AgentP2].map(|s| rng_for(draw, s));
    let (result, tape) = play(start()?, Mode::Play { first,rest:agents,rng:rngs })?;
    let (replayed, _) = play(start()?, Mode::Replay(&tape))?;
    if replayed != result { return Err("terminal result diverged".into()); }
    let mut hash = Fnv1a::new();
    hash.write(&draw.to_le_bytes());
    for (opener,agent) in first.into_iter().zip(agents) {
        if opener.name()!=agent.name() { hash.write(opener.name().as_bytes()); }
        hash.write(agent.name().as_bytes());
    }
    let mut text = format!("{result:?}\n");
    let mut refused = 0;
    for a in &tape {
        refused += usize::from(!a.accepted);
        writeln!(text, "{} {:?} {} {}", a.request, a.side, format_choice(&a.choice, 1), a.accepted).unwrap();
    }
    hash.write(text.as_bytes());
    Ok(Game { result, decisions: tape.len() - refused, refused, digest: hash.digest() })
}

#[test]
fn replay_checks_order_length_and_refusals() {
    let source = super::generator().unwrap();
    let [a,b] = [524288000,524288001].map(|k| super::generate(&source,k).unwrap());
    let start = || opening(&a, &b, SideId::P1, 7).unwrap();
    let agents: [&dyn Agent;2] = [&super::simple::Simple, &super::simple::Simple];
    let rngs = [Stream::AgentP1, Stream::AgentP2].map(|s| rng_for(7,s));
    let (end, mut tape) = play(start(), Mode::Play { first:agents,rest:agents,rng:rngs }).unwrap();
    assert_eq!(tape[0].request, 1);
    assert_eq!(tape[0].side, SideId::P1);
    assert_eq!(play(start(), Mode::Replay(&tape)).unwrap().0, end);
    assert!(play(start(), Mode::Replay(&tape[..tape.len()-1])).is_err());
    tape[0].accepted = !tape[0].accepted;
    assert!(play(start(), Mode::Replay(&tape)).is_err());
    tape[0].accepted = !tape[0].accepted;
    tape.push(tape[0]);
    assert!(play(start(), Mode::Replay(&tape)).is_err());
    tape.pop();
    tape[0].side = SideId::P2;
    assert!(play(start(), Mode::Replay(&tape)).is_err());
}

#[test]
fn unsupported_agent_cannot_invoke_a_fallback() {
    struct Missing;
    impl Agent for Missing {
        fn name(&self) -> &str { "missing" }
        fn decide(&self, _: &PlayerView<'_>, _: &pikapro::LegalActions, _: &mut BattleRng) -> Option<Choice> {
            None
        }
    }
    let source = super::generator().unwrap();
    let teams = [524288000,524288001].map(|key| super::generate(&source,key).unwrap());
    assert_eq!(verified(&teams, 7, [&Missing, &super::simple::Simple]).err().as_deref(),
        Some("empty decision"));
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
