//! The opponents a battle can be played against. Each sees only its own Showdown channel.

use std::sync::Arc;
use std::time::Duration;

use pikapro::BattleRng;
use pikapro::Format;
use pikapro::Seed;
use pikapro_rl::baselines::MaxBasePowerPolicy;
use pikapro_rl::baselines::SimpleHeuristicsPolicy;
use pikapro_rl::policy::Policy;
use pikapro_rl::policy::RandomPolicy;
use pikapro_rl::session::ChannelSession;
use pikapro_teams::random_battle::RandomBattle;

use crate::contract::OpponentInfo;
use crate::planner::Planner;
use crate::planner::Style;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgentKind {
    #[default]
    Ace,
    Strategist,
    Tactician,
    Foresight,
    Search,
    Heuristic,
    MaxPower,
    Random,
}

impl AgentKind {
    pub const ALL: [Self; 8] = [
        Self::Ace,
        Self::Strategist,
        Self::Tactician,
        Self::Foresight,
        Self::Search,
        Self::Heuristic,
        Self::MaxPower,
        Self::Random,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Heuristic => "heuristic",
            Self::Search => "search",
            Self::Foresight => "foresight",
            Self::Tactician => "tactician",
            Self::Strategist => "strategist",
            Self::Ace => "ace",
            Self::MaxPower => "max-power",
            Self::Random => "random",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }

    /// Whether a time budget changes how this opponent plays.
    pub fn takes_budget(self) -> bool {
        matches!(self, Self::Search | Self::Foresight | Self::Tactician | Self::Strategist | Self::Ace)
    }

    pub fn info(self, format: &str, budget: Duration) -> OpponentInfo {
        let (name, description) = match self {
            Self::Heuristic => (
                "Porygon Heuristic",
                "Scores each active Pokémon's moves and switches by type matchup and estimated damage. \
                 It does not search or plan the two actions together.",
            ),
            Self::Search => (
                "Porygon Search",
                "Plays both active Pokémon's actions together. It guesses your hidden sets, imagines a few \
                 turns of play for each pair of actions, and picks the pair that does best.",
            ),
            Self::Foresight => (
                "Porygon Foresight",
                "Searches like Porygon Search. In half of the battles it imagines, you search for \
                 your own best reply too.",
            ),
            Self::Tactician => (
                "Porygon Tactician",
                "Searches like Porygon Foresight, but expects you to see its plans coming. It rates each \
                 position by what decided games between Porygon's own agents, instead of playing on.",
            ),
            Self::Strategist => (
                "Porygon Strategist",
                "Searches like Porygon Tactician, but expects you to answer its plans more often. A small \
                 neural network trained on Porygon's own games rates each position from both teams.",
            ),
            Self::Ace => (
                "Porygon Ace",
                "Searches like Porygon Strategist with a small part of its thinking time. A newer network rates \
                 each position, and the best plans are also rated one turn later.",
            ),
            Self::MaxPower => (
                "Porygon Max Power",
                "Picks the move with the highest base power and a random foe.",
            ),
            Self::Random => ("Porygon Random", "Picks a random legal action."),
        };
        let description = if self.takes_budget()
            && Format::by_id(format).is_some_and(|format| crate::teams::champions(&format).is_some())
        {
            "Searches joint actions over imagined battles, with legal Champions sets for the foe's hidden \
             Pokémon and Mega Evolution in the imagined play. No learned evaluator trained on random \
             battles rates these positions yet."
        } else {
            description
        };
        OpponentInfo {
            id: self.id().into(),
            name: name.into(),
            description: description.into(),
            budget_ms: self.takes_budget().then(|| u32::try_from(budget.as_millis()).unwrap_or(u32::MAX)),
        }
    }

    /// The opponent's way of playing `format`, taking at most about `budget` for one choice.
    ///
    /// # Errors
    ///
    /// Returns a message if the opponent does not play `format`.
    pub fn policy(self, format: &str, budget: Duration) -> Result<Arc<dyn Policy>, String> {
        let heuristic = || SimpleHeuristicsPolicy::new().with_setup_moves().with_request_tera_type();
        Ok(match self {
            Self::Heuristic => Arc::new(heuristic()),
            Self::Search | Self::Foresight | Self::Tactician | Self::Strategist | Self::Ace => {
                let style = match self {
                    Self::Foresight => Style::Foresight,
                    Self::Tactician => Style::Tactician,
                    Self::Strategist => Style::Strategist,
                    Self::Ace => Style::Ace,
                    _ => Style::Search,
                };
                let format_obj = Format::by_id(format).ok_or_else(|| format!("unknown format {format}"))?;
                if crate::teams::champions(&format_obj).is_some() {
                    return Ok(Arc::new(Planner::new_champions(
                        format_obj.dex,
                        &format_obj,
                        Arc::new(heuristic()),
                        budget,
                        style,
                    )));
                }
                let teams = RandomBattle::for_format(format)
                    .ok_or_else(|| format!("the {} opponent does not play {format}", self.id()))?;
                Arc::new(Planner::new(format_obj.dex, teams, Arc::new(heuristic()), budget, style))
            }
            Self::MaxPower => Arc::new(MaxBasePowerPolicy),
            Self::Random => Arc::new(RandomPolicy),
        })
    }
}

/// An agent in its seat: it reads one side's channel and answers with Showdown choices.
pub struct SeatedAgent {
    seat: ChannelSession,
    policy: Arc<dyn Policy>,
    rng: BattleRng,
}

impl SeatedAgent {
    pub fn try_new(format: &str, name: &str, policy: Arc<dyn Policy>, seed: u64) -> Result<Self, String> {
        let options = pikapro_rl::session::SessionOptions::default().with_username(Some(name.to_owned()));
        let rng = BattleRng::new(Seed::fast(seed));
        Ok(Self { seat: ChannelSession::new(format, options)?, policy, rng })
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
        let legal = self.seat.legal();
        let choice = self.policy.choose(&self.seat.view(), &legal, &mut self.rng);
        self.seat.choice_text(&choice).map(Some)
    }

    /// Channel lines the observer did not understand.
    pub fn unknown_lines(&self) -> &[String] {
        self.seat.unknown_line_texts()
    }
}
