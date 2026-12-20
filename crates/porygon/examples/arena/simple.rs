use pikapro_view::PlayerView;
use porygon::agent::Agent;

pub struct Simple;

impl Agent for Simple {
    fn name(&self) -> &str { "pikapro-simple-setup-tera" }

    fn decide(&self, view: &PlayerView<'_>, legal: &pikapro::LegalActions,
              rng: &mut pikapro::BattleRng) -> Option<pikapro::Choice> {
        use pikapro_rl::{baselines::SimpleHeuristicsPolicy, policy::Policy};
        Some(SimpleHeuristicsPolicy::new().with_setup_moves().with_request_tera_type()
            .choose(view, legal, rng))
    }
}
