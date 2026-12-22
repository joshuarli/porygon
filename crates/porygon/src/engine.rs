//! Battle engine adapter: runs one battle with observation-only
//! agents, records decisions, and verifies by replay.
//!
//! The hot path records decisions only (request, side, canonical
//! choice string). Rendering, projection, and instrumentation are
//! separate passes over the recorded tape, so the hot loop never
//! pays for them.

use pikapro::{Battle, BattleOptions, BattleRng, Format, Progress, Request, Seed, SideId};
use pikapro_protocol::{format_choice, parse_choice_for};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};

use crate::{
    agent::Agent,
    contract::{Decision, Stream, stream_seed},
};

pub const MAX_REQUESTS: u32 = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedBattle {
    pub decisions: Vec<Decision>,
    pub outcome: crate::contract::Outcome,
    pub turns: u16,
    pub winner: Option<SideId>,
    pub reason: pikapro::EndReason,
}

/// Decode a canonical submitted singles command, retaining the requested
/// Tera when hidden Imprison makes the simulator resolve it as Struggle.
pub fn replay_choice(battle: &Battle, side: SideId, text: &str) -> Result<pikapro::Choice,String> {
    use pikapro::{Choice,Gimmick,SlotAction};
    let parsed = parse_choice_for(battle,side,text,&[]).map_err(|e| format!("decode choice: {e:?}"))?;
    if format_choice(&parsed,1)==text { return Ok(parsed); }
    if let Choice::Actions([SlotAction::Move { index, target:None, gimmick:None }, SlotAction::Pass]) = parsed
        && battle.request(side)==Request::Move
        && battle.state().side(side).active(0).is_some_and(|mon| !mon.has_usable_move())
    {
        let intent = Choice::single(SlotAction::Move {
            index, target:None, gimmick:Some(Gimmick::Terastallize),
        });
        if format_choice(&intent,1)==text && battle.legal_actions(side).is_legal(&intent) {
            let own = OwnOverlay::from_request(&battle.request_data(side));
            if pikapro::legal::shown_actions(battle,side,&own.revealed()).is_legal(&intent) {
                return Ok(intent);
            }
        }
    }
    Err("non-canonical replay decision".into())
}

pub struct Runner<'a> {
    pub agents: [&'a dyn Agent; 2],
    pub request_cap: u32,
}

impl<'a> Runner<'a> {
    pub fn new(agents: [&'a dyn Agent; 2]) -> Self {
        Self { agents, request_cap: MAX_REQUESTS }
    }

    /// Play one battle. `teams` are already validated. `match_seed`
    /// derives independent battle/agent streams. `replay`, when
    /// given, replays recorded decisions instead of asking agents.
    pub fn run(
        &self,
        teams: [pikapro::Team; 2],
        match_seed: u64,
        replay: Option<&[Decision]>,
    ) -> Result<RecordedBattle, String> {
        let format = Format::gen9_ou();
        let seed = Seed::fast(stream_seed(match_seed, Stream::Battle));
        let mut battle = Battle::new(format.clone(), teams, BattleOptions::new(seed))
            .map_err(|e| format!("start: {e}"))?;
        let mut tracker = PublicTracker::for_format(&format);
        let mut rngs: [BattleRng; 2] = SideId::BOTH.map(|side| {
            let stream = if side == SideId::P1 { Stream::AgentP1 } else { Stream::AgentP2 };
            BattleRng::new(Seed::fast(stream_seed(match_seed, stream)))
        });
        let mut decisions = Vec::new();
        for request in 1..=self.request_cap + 1 {
            if let Some(result) = battle.result() {
                if replay.is_some_and(|all| decisions.len() != all.len()) {
                    return Err("replay has trailing decisions after terminal state".into());
                }
                let outcome = match result.winner {
                    Some(SideId::P1) => crate::contract::Outcome::P1,
                    Some(SideId::P2) => crate::contract::Outcome::P2,
                    None => crate::contract::Outcome::Draw,
                };
                return Ok(RecordedBattle {
                    decisions,
                    outcome,
                    turns: result.turns,
                    winner: result.winner,
                    reason: result.reason,
                });
            }
            if request > self.request_cap {
                return Err("request budget exceeded; not a completed battle".into());
            }
            for event in battle.drain_events() {
                tracker.apply(&event);
            }
            let pending = SideId::BOTH.map(|side| battle.request(side) != Request::Wait);
            let required = pending.iter().filter(|&&p| p).count();
            if required == 0 {
                return Err("nonterminal battle without a requesting side".into());
            }
            let mut submitted = 0usize;
            for side in SideId::BOTH.into_iter().filter(|s| pending[s.index()]) {
                let legal = *battle.legal_actions(side);
                let choice = if let Some(all) = replay {
                    let record = all
                        .get(decisions.len())
                        .ok_or("replay ends before a required choice")?;
                    if record.request != request || record.side != side {
                        return Err("replay decision belongs to another request or side".into());
                    }
                    replay_choice(&battle,side,&record.choice)?
                } else {
                    let mut own = OwnOverlay::from_request(&battle.request_data(side));
                    loop {
                        let shown = pikapro::legal::shown_actions(&battle, side, &own.revealed());
                        let view = PlayerView::new(side, &tracker, &own);
                        let choice = self.agents[side.index()]
                            .decide(&view, &shown, &mut rngs[side.index()])
                            .ok_or("agent returned no legal choice")?;
                        if !shown.is_legal(&choice) {
                            return Err("choice outside the visible request".into());
                        }
                        if legal.is_legal(&choice) {
                            break choice;
                        }
                        let pikapro::Choice::Actions(actions) = choice else {
                            return Err("invalid preview".into());
                        };
                        let refused = match actions[0] {
                            pikapro::SlotAction::Switch(_) => pikapro_view::Unavailable::Switch,
                            pikapro::SlotAction::Move { index, .. } => pikapro_view::Unavailable::Move { index },
                            pikapro::SlotAction::Pass => return Err("invalid pass".into()),
                        };
                        if !own.reject(&battle, 0, refused) {
                            return Err("unavailable choice revealed no new restriction".into());
                        }
                    }
                };
                if !legal.is_legal(&choice) {
                    return Err("illegal choice refused before submission".into());
                }
                let progress = battle
                    .submit(side, choice)
                    .map_err(|e| format!("submit: {e:?}"))?;
                decisions.push(Decision {
                    request,
                    side,
                    choice: format_choice(&choice, 1),
                });
                submitted += 1;
                let expected = if submitted == required { Progress::Resolved } else { Progress::Waiting };
                if progress != expected {
                    return Err("unexpected advancement before all required choices".into());
                }
            }
        }
        Err("request budget exceeded; not a completed battle".into())
    }
}

/// Play with one agent per side, then verify by replay. Returns the
/// verified record. Replay must reproduce the identical decision
/// tape and outcome, or the battle is rejected.
pub fn play_verified<'a>(
    runner: &Runner<'a>,
    teams: [pikapro::Team; 2],
    match_seed: u64,
) -> Result<RecordedBattle, String> {
    let first = runner.run(teams.clone(), match_seed, None)?;
    let replayed = runner.run(teams, match_seed, Some(&first.decisions))?;
    if first != replayed {
        return Err("replay drift: decision tape or outcome changed".into());
    }
    Ok(first)
}
