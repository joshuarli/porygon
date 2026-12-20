//! Observation-only agent trait and the view construction it consumes.
//!
//! An agent never sees `Battle`, `BattleState`, or the foe's request.
//! The engine builds a [`PlayerView`] (public tracker + own request
//! overlay) and hands it to [`Agent::decide`] together with the
//! side's legal actions. The decision is a [`Choice`]; the engine
//! re-checks it against the legal set before submitting.

use pikapro::{Choice, LegalActions};
use pikapro_view::PlayerView;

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
