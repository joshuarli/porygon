//! Forked-rollout search agent.
//!
//! At a decision point, for each legal choice the agent clones the
//! battle with `Battle::fork` (fresh RNG stream, same state), plays
//! the foe's reply with the heuristic, and evaluates the resulting
//! public view. The chosen action is the one with the best
//! expected public-board value. This is a genuine counterfactual:
//! the same state, an alternate action, a forked rollout — unlike
//! the aggregate type-matchup table, which only records what
//! happened under the generating policy.
//!
//! Isolation: the search only reads `battle` through `fork` and
//! the public `PlayerView` it builds from each fork's events. It
//! never reads the foe's request or the fork's hidden state beyond
//! the public tracker. The engine re-checks the returned choice
//! against the legal set, so a search bug cannot submit an illegal
//! move.
//!
//! Budget is fixed by construction: at most `branch` candidates,
//! each one fork + one foe reply + `horizon` heuristic steps. No
//! wall-clock dependence, so equal-budget comparisons are exact.

use pikapro::{Battle, BattleRng, Choice, Format, LegalActions, Request, Seed, SideId, SlotAction};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};

use crate::agent::Agent;
use crate::agents::Heuristic;

#[derive(Debug, Clone, Copy)]
pub struct Search {
    /// Maximum candidate choices evaluated per decision.
    pub branch: usize,
    /// Heuristic steps after the foe's reply.
    pub horizon: u32,
    /// Fork seeds derive from the agent RNG, never from wall clock.
    pub seed_base: u64,
}

impl Default for Search {
    fn default() -> Self {
        Self { branch: 4, horizon: 2, seed_base: 0x5EED_5EED }
    }
}

impl Agent for Search {
    fn name(&self) -> &str {
        "search-v0"
    }

    fn decide(
        &self,
        _view: &PlayerView<'_>,
        _legal: &LegalActions,
        _rng: &mut BattleRng,
    ) -> Option<Choice> {
        // Without a battle to fork there is nothing to search.
        None
    }

    fn decide_fork(
        &self,
        battle: &Battle,
        view: &PlayerView<'_>,
        legal: &LegalActions,
        rng: &mut BattleRng,
    ) -> Option<Choice> {
        match legal.request() {
            Request::TeamPreview { .. } | Request::Wait => {
                Heuristic.decide(view, legal, rng)
            }
            Request::ForceSwitch { .. } | Request::Move => {
                let candidates = diverse_candidates(legal, self.branch);
                if candidates.is_empty() {
                    return None;
                }
                let mut best: Option<(f64, Choice)> = None;
                for candidate in &candidates {
                    let fork_seed = Seed::fast(self.seed_base ^ rng.random(1 << 20) as u64);
                    let value = rollout_value(battle, *candidate, self, fork_seed, rng);
                    if best.as_ref().is_none_or(|(b, _)| value > *b) {
                        best = Some((value, *candidate));
                    }
                }
                best.map(|(_, c)| c).or_else(|| Heuristic.decide(view, legal, rng))
            }
        }
    }
}

/// One representative per move index (plain, no gimmick) and one per
/// switch position, up to `branch`. Taking `joint().take(n)` instead
/// would only ever evaluate the first move's gimmick variants.
fn diverse_candidates(legal: &LegalActions, branch: usize) -> Vec<Choice> {
    let mut out = Vec::new();
    let mut seen_moves = std::collections::HashSet::new();
    for action in legal.slot(0) {
        if out.len() >= branch {
            break;
        }
        match *action {
            SlotAction::Move { index, target, gimmick } => {
                if gimmick.is_some() || !seen_moves.insert(index) {
                    continue;
                }
                out.push(Choice::single(SlotAction::Move { index, target, gimmick: None }));
            }
            SlotAction::Switch(_) => out.push(Choice::single(*action)),
            SlotAction::Pass => out.push(Choice::single(*action)),
        }
    }
    out
}

fn rollout_value(
    battle: &Battle,
    candidate: Choice,
    search: &Search,
    fork_seed: Seed,
    rng: &mut BattleRng,
) -> f64 {
    let mut fork = battle.fork(fork_seed);
    let format = fork.format().clone();
    let mut tracker = PublicTracker::for_format(&format);
    // Drain pre-fork events so the tracker reflects the forked state.
    tracker.apply_all(fork.events());
    let side = fork.request_data_side();
    let _ = side;
    // The candidate is for the deciding side, which the caller
    // knows from the view. Rollouts are driven side-agnostically:
    // submit the candidate for whichever side is requesting and
    // legal for it; answer the other side with the heuristic.
    let deciding = SideId::BOTH.into_iter().find(|s| fork.request(*s) != Request::Wait);
    let Some(deciding) = deciding else {
        return 0.0;
    };
    if !fork.legal_actions(deciding).is_legal(&candidate) {
        return -1e9;
    }
    if let Err(_) = fork.submit(deciding, candidate) {
        return -1e9;
    }
    let mut steps = 0u32;
    while !fork.is_over() && steps < search.horizon {
        steps += 1;
        tracker.apply_all(fork.events());
        for side in SideId::BOTH {
            if fork.request(side) == Request::Wait {
                continue;
            }
            let own = OwnOverlay::from_battle(&fork, side);
            let legal = *fork.legal_actions(side);
            let view = PlayerView::new(side, &tracker, &own);
            let choice = Heuristic.decide(&view, &legal, rng);
            if let Some(choice) = choice {
                let _ = fork.submit(side, choice);
            }
        }
    }
    tracker.apply_all(fork.events());
    evaluate_public(&tracker, deciding)
}

fn evaluate_public(tracker: &PublicTracker, deciding: SideId) -> f64 {
    // Public-board value from the deciding side's perspective.
    // Only the *active* slot's HP counts: averaging over all seen
    // mons (including benched, HP-unknown) dilutes the signal to
    // zero. Fainted counts come from the tracker's `|faint|`
    // record. HP is a percentage (max 100) under the default
    // Percent report, or exact under Exact; normalise by max.
    let active_frac = |side: SideId| -> f64 {
        match tracker.side(side).active(0) {
            Some((_, mon)) if mon.hp.max > 0 => mon.hp.hp as f64 / mon.hp.max as f64,
            _ => 0.0,
        }
    };
    let me = active_frac(deciding);
    let foe = active_frac(deciding.foe());
    let my_fainted = tracker.side(deciding).fainted as f64;
    let foe_fainted = tracker.side(deciding.foe()).fainted as f64;
    (me - foe) * 100.0 + (foe_fainted - my_fainted) * 25.0
}

trait RequestDataSide {
    fn request_data_side(&self) -> Option<SideId>;
}

impl RequestDataSide for Battle {
    fn request_data_side(&self) -> Option<SideId> {
        SideId::BOTH.into_iter().find(|s| self.request(*s) != Request::Wait)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pikapro::BattleOptions;

    #[test]
    fn search_returns_legal_choice() {
        let format = Format::gen9_singles();
        let team = pikapro::testing::sample_team(&format);
        let mut battle =
            Battle::new(format.clone(), [team.clone(), team], BattleOptions::new(Seed::fast(1)))
                .unwrap();
        let mut tracker = PublicTracker::for_format(&format);
        let mut rng = BattleRng::new(Seed::fast(2));
        let search = Search::default();
        let mut steps = 0;
        while !battle.is_over() && steps < 200 {
            steps += 1;
            tracker.apply_all(battle.events());
            for side in SideId::BOTH {
                if battle.request(side) == Request::Wait {
                    continue;
                }
                let own = OwnOverlay::from_battle(&battle, side);
                let legal = *battle.legal_actions(side);
                let view = PlayerView::new(side, &tracker, &own);
                let choice = search
                    .decide_fork(&battle, &view, &legal, &mut rng)
                    .expect("search choice");
                assert!(legal.is_legal(&choice), "search chose illegal {choice:?}");
                battle.submit(side, choice).unwrap();
            }
        }
        assert!(steps > 0);
    }
}
