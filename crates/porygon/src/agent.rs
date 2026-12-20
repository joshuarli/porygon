//! Observation-only agent trait and the view construction it consumes.
//!
//! An agent never sees `Battle`, `BattleState`, or the foe's request.
//! The engine builds a [`PlayerView`] (public tracker + own request
//! overlay) and hands it to [`Agent::decide`] together with the
//! side's legal actions. The decision is a [`Choice`]; the engine
//! re-checks it against the legal set before submitting.

use pikapro::{Choice, LegalActions, SideId};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};

pub trait Agent: Send + Sync {
    /// Stable identity for manifests and receipts.
    fn name(&self) -> &str;

    /// Pick a legal choice for `side` from the observation-only view.
    /// Implementations must not retain the view or reach into the
    /// engine; they return a choice only.
    fn decide(
        &self,
        view: &PlayerView<'_>,
        legal: &LegalActions,
        rng: &mut pikapro::BattleRng,
    ) -> Option<Choice>;
}

/// Build the observation for `side` from the engine, consuming only
/// events already emitted and the side's own request. Callers must
/// apply pending events to `tracker` first (see `engine::run`).
pub fn observe<'a>(
    battle: &pikapro::Battle,
    tracker: &'a PublicTracker,
    side: SideId,
    own: &'a OwnOverlay,
) -> PlayerView<'a> {
    let _ = battle;
    PlayerView::new(side, tracker, own)
}

/// Own overlay for `side`, built from the battle's request data only.
pub fn own_overlay(battle: &pikapro::Battle, side: SideId) -> OwnOverlay {
    OwnOverlay::from_battle(battle, side)
}
