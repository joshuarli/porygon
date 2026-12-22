//! Mirrored matches between the opponents `make play` offers. Run by hand:
//! `PLAY_STRENGTH_EPISODES=500 cargo test --release --test strength -- --ignored --nocapture`.

use std::env;
use std::fmt;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

use pikapro::BattleRng;
use pikapro::Choice;
use pikapro::Format;
use pikapro::LegalActions;
use pikapro_rl::eval;
use pikapro_rl::eval::EvalConfig;
use pikapro_rl::policy::Policy;
use pikapro_rl::vec::Teams;
use pikapro_teams::Mode;
use pikapro_teams::TeamGenerator;
use pikapro_view::PlayerView;
use porygon_play::agents::AgentKind;

struct Timed {
    policy: Arc<dyn Policy>,
    times: Mutex<Vec<Duration>>,
}

impl fmt::Debug for Timed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.policy.fmt(f)
    }
}

impl Policy for Timed {
    fn choose(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Choice {
        let start = Instant::now();
        let choice = self.policy.choose(view, legal, rng);
        let taken = start.elapsed();
        assert!(legal.is_legal(&choice), "{choice:?} is not legal");
        self.times.lock().expect("no timed choice panicked").push(taken);
        choice
    }
}

#[test]
#[ignore = "a measurement, not a check"]
fn opponents_by_strength() {
    let name = env::var("PLAY_STRENGTH_FORMAT").unwrap_or_else(|_| "gen9randomdoublesbattle".into());
    let episodes = env::var("PLAY_STRENGTH_EPISODES").ok().and_then(|text| text.parse().ok()).unwrap_or(200);
    let pairs = env::var("PLAY_STRENGTH_PAIRS")
        .unwrap_or_else(|_| "heuristic:random heuristic:max-power search:heuristic".into());
    let format = Format::by_id(&name).expect("a known format");
    for pair in pairs.split_whitespace() {
        let players = pair.split(':').map(|id| {
            let kind = AgentKind::from_id(id).expect("a known opponent");
            Arc::new(Timed { policy: kind.policy(&name, Duration::MAX).expect("the opponent plays the format"), times: Mutex::default() })
        });
        let players: Vec<Arc<Timed>> = players.collect();
        let generator = TeamGenerator::new(&format, Mode::Sets).expect("a team generator");
        let mut config = EvalConfig::new(format.clone(), Teams::Generator(Arc::new(generator)), episodes);
        config.seed = env::var("PLAY_STRENGTH_SEED").ok().and_then(|text| text.parse().ok()).unwrap_or(0);
        let record = eval::evaluate(players[0].clone(), players[1].clone(), &config).expect("a finished evaluation");
        println!("{name} {pair}: {record}, {:.1} turns a game", record.turns as f64 / record.games() as f64);
        for (player, id) in players.iter().zip(pair.split(':')) {
            let mut times = player.times.lock().expect("no timed choice panicked");
            times.sort();
            let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize].as_secs_f64() * 1000.0;
            println!(
                "  {id}: {} decisions, median {:.2} ms, 95th percentile {:.2} ms, longest {:.2} ms",
                times.len(), at(0.5), at(0.95), at(1.0),
            );
        }
    }
}
