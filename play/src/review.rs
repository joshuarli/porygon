//! A look back at a finished battle: what Porygon makes of each decision the player took.
//!
//! The battle is replayed from its record. The reviewer reads the player's own channel only, so an
//! opinion rests on what the player could know at the time.

use std::time::Duration;

use pikapro::BattleRng;
use pikapro::Seed;
use pikapro::SideId;
use pikapro_rl::session::ChannelSession;
use pikapro_rl::session::SessionOptions;
use porygon::contract::Decision;

use crate::agents;
use crate::contract::Opinion;
use crate::planner::Planner;
use crate::planner::Style;
use crate::record::BattleRecord;
use crate::session::Session;

const PLAYER: SideId = SideId::P1;
/// Long enough that the search always runs to its end, so a review does not depend on the machine.
const BUDGET: Duration = Duration::from_secs(60);

pub struct Reviewer {
    planner: Planner,
    seat: ChannelSession,
    session: Session,
    decisions: std::vec::IntoIter<Decision>,
    rng: BattleRng,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reviewed {
    pub turn: u16,
    pub opinion: Option<Opinion>,
}

impl Reviewer {
    /// # Errors
    ///
    /// Returns a message if Porygon has no opinion on the record's format, or cannot start the battle.
    pub fn new(record: &BattleRecord) -> Result<Self, String> {
        let setup = record.setup()?;
        let planner = agents::planner(Style::Mastermind, &setup.format, BUDGET)?;
        let options = SessionOptions::default().with_username(Some(setup.names[PLAYER.index()].clone()));
        let mut seat = ChannelSession::new(&setup.format, options)?;
        let (session, first) = Session::start(&setup)?;
        seat.feed_many(&first.sides[PLAYER.index()].lines);
        let rng = BattleRng::new(Seed::fast(setup.seeds.agent));
        Ok(Self { planner, seat, session, decisions: record.decisions().into_iter(), rng })
    }

    /// How many of the player's decisions are still to be reviewed.
    pub fn remaining(&self) -> usize {
        self.decisions.as_slice().iter().filter(|decision| decision.side == PLAYER).count()
    }

    fn step(&mut self, decision: &Decision) -> Result<Option<Reviewed>, String> {
        let reviewed = (decision.side == PLAYER).then(|| self.review(&decision.choice));
        let step = self.session.submit(decision.side, &decision.choice).map_err(|error| error.to_string())?;
        self.seat.feed_many(&step.sides[PLAYER.index()].lines);
        match self.seat.error() {
            Some(error) => Err(error.to_owned()),
            None => Ok(reviewed),
        }
    }

    fn review(&mut self, choice: &str) -> Reviewed {
        let legal = self.seat.legal();
        let played = self.session.read_choice(PLAYER, choice);
        let view = self.seat.view();
        let opinion = played.and_then(|played| self.planner.review(&view, &legal, played, &mut self.rng));
        let turn = view.public.turn;
        if let Some(played) = played {
            // Tells the seat which revival is under way. It has nothing to say about a choice it
            // does not know to be legal.
            let _ = self.seat.choice_text(&played);
        }
        Reviewed { turn, opinion }
    }
}

/// The player's decisions in order. Nothing useful follows an error.
impl Iterator for Reviewer {
    type Item = Result<Reviewed, String>;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(decision) = self.decisions.next() {
            if let Some(reviewed) = self.step(&decision).transpose() {
                return Some(reviewed);
            }
        }
        None
    }
}
