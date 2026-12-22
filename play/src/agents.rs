//! The opponents a battle can be played against. Each sees only its own Showdown channel.

use std::sync::Arc;

use pikapro::BattleRng;
use pikapro::Choice;
use pikapro::Seed;
use pikapro_rl::baselines::MaxBasePowerPolicy;
use pikapro_rl::baselines::SimpleHeuristicsPolicy;
use pikapro_rl::policy::Policy;
use pikapro_rl::policy::RandomPolicy;
use pikapro_rl::session::ChannelSession;

use crate::contract::OpponentInfo;

/// Chooses for the side whose channel `seat` follows.
pub trait Agent: Send {
    fn choose(&mut self, seat: &mut ChannelSession) -> Result<Choice, String>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgentKind {
    #[default]
    Heuristic,
    MaxPower,
    Random,
}

impl AgentKind {
    pub const ALL: [Self; 3] = [Self::Heuristic, Self::MaxPower, Self::Random];

    pub fn id(self) -> &'static str {
        match self {
            Self::Heuristic => "heuristic",
            Self::MaxPower => "max-power",
            Self::Random => "random",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }

    pub fn info(self) -> OpponentInfo {
        let (name, description) = match self {
            Self::Heuristic => (
                "Porygon Heuristic",
                "Scores each active Pokémon's moves and switches by type matchup and estimated damage. \
                 It does not search or plan the two actions together.",
            ),
            Self::MaxPower => (
                "Porygon Max Power",
                "Picks the move with the highest base power and a random foe.",
            ),
            Self::Random => ("Porygon Random", "Picks a random legal action."),
        };
        OpponentInfo {
            id: self.id().into(),
            name: name.into(),
            description: description.into(),
            budget_ms: None,
        }
    }

    pub fn create(self, seed: u64) -> Box<dyn Agent> {
        let policy: Arc<dyn Policy> = match self {
            Self::Heuristic => {
                Arc::new(SimpleHeuristicsPolicy::new().with_setup_moves().with_request_tera_type())
            }
            Self::MaxPower => Arc::new(MaxBasePowerPolicy),
            Self::Random => Arc::new(RandomPolicy),
        };
        Box::new(PolicyAgent { policy, rng: BattleRng::new(Seed::fast(seed)) })
    }
}

struct PolicyAgent {
    policy: Arc<dyn Policy>,
    rng: BattleRng,
}

impl Agent for PolicyAgent {
    fn choose(&mut self, seat: &mut ChannelSession) -> Result<Choice, String> {
        let legal = seat.legal();
        Ok(self.policy.choose(&seat.view(), &legal, &mut self.rng))
    }
}

/// An agent in its seat: it reads one side's channel and answers with Showdown choices.
pub struct SeatedAgent {
    seat: ChannelSession,
    agent: Box<dyn Agent>,
}

impl SeatedAgent {
    pub fn try_new(format: &str, name: &str, agent: Box<dyn Agent>) -> Result<Self, String> {
        let options = pikapro_rl::session::SessionOptions::default().with_username(Some(name.to_owned()));
        Ok(Self { seat: ChannelSession::new(format, options)?, agent })
    }

    /// Reads `lines` and returns the choice they ask for, if any.
    pub fn read(&mut self, lines: &[String]) -> Result<Option<String>, String> {
        self.seat.feed_many(lines);
        if let Some(error) = self.seat.error() {
            return Err(error.to_owned());
        }
        if !self.seat.needs_action() {
            return Ok(None);
        }
        let choice = self.agent.choose(&mut self.seat)?;
        self.seat.choice_text(&choice).map(Some)
    }

    /// Channel lines the observer did not understand.
    pub fn unknown_lines(&self) -> &[String] {
        self.seat.unknown_line_texts()
    }
}
