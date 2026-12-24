//! A search over both active Pokémon's actions together.
//!
//! Every joint action is tried in the same imagined battles: the foe's hidden sets are drawn from
//! the format's own generator, its actions from a simple model of play, and a few turns are played
//! on. Actions that do badly are dropped early so the rest get more battles.

use std::cmp::Ordering;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

use pikapro::BattleRng;
use pikapro::Choice;
use pikapro::LegalActions;
use pikapro::Request;
use pikapro::Seed;
use pikapro::SlotAction;
use pikapro::Target;
use pikapro::data::Dex;
use pikapro::data::gen9::moves as mv;
use pikapro_rl::policy::Policy;
use pikapro_teams::random_battle::RandomBattle;
use pikapro_view::OwnMoves;
use pikapro_view::PlayerView;

mod damage;
#[cfg(test)]
mod fit;
mod judge;
#[cfg(test)]
mod learn;
mod net;
mod playout;
mod turn;
mod world;

use damage::Place;
use judge::Weights;
use net::Net;
use net::Sheet;
use turn::Action;
use turn::Joint;
use world::FOE;
use world::MINE;
use world::Prior;
use world::World;

/// Turns played on after the one being decided.
const TURNS_AHEAD: usize = 2;
/// How far `Mastermind` and `Ace` move their rating towards the one they give a turn later.
const LATER_TRUST: f32 = 0.35;
const REPLY_ROUNDS: [(usize, u32); 3] = [(usize::MAX, 5), (12, 8), (4, 16)];

/// How the planner imagines the foe and rates where a battle leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// The foe plays simply.
    Search,
    /// In half of the imagined battles, the foe searches for its own best reply to simple play.
    Foresight,
    /// As `Foresight`, but that foe expects a searched action in half of the battles it tries. No
    /// further turns are played: weights fitted to the results of self-play rate the position.
    Tactician,
    /// As `Tactician`, but the foe searches in three of four imagined battles, and a network rates the
    /// position. A foe that always searches makes for worse play against one that does not.
    Strategist,
    /// As `Strategist`, with stricter rules in imagined worlds and a one-turn lookahead blend.
    Mastermind,
    /// As `Mastermind`, with a small part of its search. Only actions that pass the first round are
    /// rated a turn later.
    Ace,
}

impl Style {
    /// Whether the foe searches in the imagined battle numbered `scenario`, counting from 1.
    fn foresees(self, scenario: u64) -> bool {
        match self {
            Self::Search => false,
            Self::Foresight | Self::Tactician => scenario % 2 == 1,
            Self::Strategist | Self::Mastermind | Self::Ace => scenario % 4 != 3,
        }
    }

    fn strict(self) -> bool {
        matches!(self, Self::Mastermind | Self::Ace)
    }

    fn effort(self) -> Effort {
        match self {
            Self::Search | Self::Foresight | Self::Tactician => Effort {
                rounds: [(usize::MAX, 24), (48, 72), (16, 200), (6, 500)],
                foreseen: 40,
                replies: REPLY_ROUNDS,
            },
            Self::Strategist | Self::Mastermind => Effort {
                rounds: [(usize::MAX, 6), (48, 18), (16, 50), (6, 125)],
                foreseen: 120,
                replies: REPLY_ROUNDS,
            },
            Self::Ace => Effort {
                rounds: [(usize::MAX, 2), (24, 6), (10, 12), (4, 24)],
                foreseen: 12,
                replies: [(usize::MAX, 1), (6, 2), (3, 4)],
            },
        }
    }
}

/// How much a decision tries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effort {
    /// How many joint actions are kept, and in how many more battles each is tried.
    pub rounds: [(usize, u32); 4],
    /// In how many different battles the foe is imagined to search.
    pub foreseen: usize,
    /// The same as `rounds` for the foe's joint actions, when the foe searches too.
    pub replies: [(usize, u32); 3],
}

impl Effort {
    /// Parses `FORESEEN_ROUNDS_REPLIES`, with each round `KEEPxBATTLES` and `all` for no limit.
    ///
    /// # Errors
    ///
    /// Returns an error if `spec` does not have three parts with 4 own rounds and 3 reply rounds.
    pub fn parse(spec: &str) -> Result<Self, String> {
        fn parse_rounds<const N: usize>(text: &str) -> Result<[(usize, u32); N], String> {
            let found: Vec<(usize, u32)> = text
                .split('.')
                .map(|round| {
                    let (keep, battles) = round
                        .split_once('x')
                        .ok_or_else(|| format!("expected KEEPxBATTLES, got {round}"))?;
                    let keep = if keep == "all" {
                        usize::MAX
                    } else {
                        keep.parse().map_err(|_| format!("invalid keep count: {keep}"))?
                    };
                    let battles = battles.parse().map_err(|_| format!("invalid battle count: {battles}"))?;
                    Ok((keep, battles))
                })
                .collect::<Result<_, String>>()?;
            found.try_into().map_err(|_| format!("expected {N} rounds in {text}"))
        }
        let parts: Vec<&str> = spec.split('_').collect();
        if parts.len() != 3 {
            return Err(format!("expected FORESEEN_ROUNDS_REPLIES, got {spec}"));
        }
        let foreseen = parts[0].parse().map_err(|_| format!("invalid foreseen count: {}", parts[0]))?;
        Ok(Self { foreseen, rounds: parse_rounds(parts[1])?, replies: parse_rounds(parts[2])? })
    }
}

pub struct Planner {
    prior: Prior,
    fallback: Arc<dyn Policy>,
    budget: Duration,
    style: Style,
    weights: Weights,
    effort: Effort,
    later_trust: f32,
    /// The first of `effort`'s rounds that looks a turn ahead.
    later_from: usize,
    net: Option<Net>,
    champions: bool,
}

impl fmt::Debug for Planner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Planner").field("budget", &self.budget).finish_non_exhaustive()
    }
}

struct Candidate {
    choice: Choice,
    joint: Joint,
    total: f32,
}

fn aftermath(mut world: World, dex: &Dex, joint: Joint, reply: Option<Joint>, rng: &mut BattleRng) -> World {
    if let Some(reply) = reply {
        turn::play(&mut world, dex, [joint, reply], rng);
    } else {
        for (slot, action) in joint.into_iter().enumerate() {
            if let Action::Switch(index) = action {
                turn::switch_in(&mut world, dex, Place { side: MINE, slot }, index);
            }
        }
        turn::replace_fainted(&mut world, dex, rng);
    }
    world
}

fn play_on(world: &mut World, dex: &Dex, rng: &mut BattleRng) {
    let joints = [playout::choose(world, dex, MINE, rng), playout::choose(world, dex, FOE, rng)];
    turn::play(world, dex, joints, rng);
}

impl Planner {
    /// `fallback` answers what is not a move or a switch. Past `budget` a decision settles for
    /// the battles imagined so far.
    pub fn new(dex: &Dex, format: RandomBattle, fallback: Arc<dyn Policy>, budget: Duration, style: Style) -> Self {
        let net = match style {
            Style::Strategist => Some(Net::strategist(dex)),
            Style::Mastermind | Style::Ace => Some(Net::mastermind(dex)),
            _ => None,
        };
        let later_trust = if style.strict() { LATER_TRUST } else { 0.0 };
        Self {
            prior: Prior::new(dex, format),
            fallback,
            budget,
            style,
            weights: judge::WEIGHTS,
            effort: style.effort(),
            later_trust,
            later_from: usize::from(style == Style::Ace),
            net,
            champions: false,
        }
    }

    /// A planner for a Champions format. The learned networks and fitted
    /// weights were trained on Gen 9 random battles, so none of them rates a
    /// Champions position: imagined battles are played on and scored by
    /// `playout`, the `Search` baseline, at `style`'s effort.
    pub fn new_champions(
        dex: &Dex,
        format: &pikapro::Format,
        fallback: Arc<dyn Policy>,
        budget: Duration,
        style: Style,
    ) -> Self {
        Self {
            prior: Prior::new_champions(dex, format),
            fallback,
            budget,
            style,
            weights: judge::WEIGHTS,
            effort: style.effort(),
            later_trust: 0.0,
            later_from: usize::from(style == Style::Ace),
            net: None,
            champions: true,
        }
    }

    pub fn with_effort(mut self, effort: Effort) -> Self {
        self.effort = effort;
        self
    }

    pub fn with_later_from(mut self, round: usize) -> Self {
        self.later_from = round;
        self
    }

    pub fn with_later_trust(mut self, later_trust: f32) -> Self {
        self.later_trust = later_trust;
        self
    }

    /// The value of `joint` in one imagined battle.
    fn imagine(
        &self,
        world: World,
        dex: &Dex,
        sheet: Option<&Sheet<'_>>,
        joint: Joint,
        reply: Option<Joint>,
        rng: &mut BattleRng,
    ) -> f32 {
        self.rate(aftermath(world, dex, joint, reply, rng), dex, sheet, rng)
    }

    fn rate(&self, mut world: World, dex: &Dex, sheet: Option<&Sheet<'_>>, rng: &mut BattleRng) -> f32 {
        if let Some(sheet) = sheet {
            return playout::decided(&world).unwrap_or_else(|| sheet.chance(&world, dex));
        }
        if self.style == Style::Tactician && !self.champions {
            return judge::chance(&world, dex, &self.weights);
        }
        for _ in 0..TURNS_AHEAD {
            if world.squads.iter().any(world::Squad::beaten) {
                break;
            }
            play_on(&mut world, dex, rng);
        }
        playout::value(&world)
    }

    fn outlook(&self, mut world: World, dex: &Dex, sheet: Option<&Sheet<'_>>, rng: &mut BattleRng) -> f32 {
        let now = self.rate(world, dex, sheet, rng);
        if self.later_trust == 0.0 || playout::decided(&world).is_some() {
            return now;
        }
        play_on(&mut world, dex, rng);
        now + self.later_trust * (self.rate(world, dex, sheet, rng) - now)
    }

    /// What `side` does in `world` if it tries its likely joint actions against simple play, with
    /// the other side doing `expected` in half of the battles.
    fn searched(
        &self,
        world: &World,
        dex: &Dex,
        sheet: Option<&Sheet<'_>>,
        side: usize,
        expected: Option<Joint>,
        rng: &mut BattleRng,
    ) -> Joint {
        let mut tried: Vec<(Joint, f32)> =
            playout::likely(world, dex, side).into_iter().map(|joint| (joint, 0.0)).collect();
        for (keep, battles) in self.effort.replies {
            tried.sort_by(|a, b| b.1.total_cmp(&a.1));
            tried.truncate(keep);
            for battle in 0..battles {
                let mut dice = BattleRng::new(Seed::fast(rng.random(u32::MAX).into()));
                let other = expected
                    .filter(|_| battle % 2 == 0)
                    .unwrap_or_else(|| playout::choose(world, dex, 1 - side, &mut dice));
                for (joint, total) in &mut tried {
                    if side == MINE {
                        *total += self.imagine(*world, dex, sheet, *joint, Some(other), &mut dice.clone());
                    } else {
                        *total -= self.imagine(*world, dex, sheet, other, Some(*joint), &mut dice.clone());
                    }
                }
            }
        }
        tried.into_iter().min_by(|a, b| b.1.total_cmp(&a.1)).map_or_else(Joint::default, |best| best.0)
    }
}

/// `action` in the planner's terms, for the Pokémon in `slot` of the choosing side.
fn translate(view: &PlayerView<'_>, slot: usize, action: SlotAction) -> Action {
    match action {
        SlotAction::Pass => Action::Pass,
        SlotAction::Switch(index) => Action::Switch(index),
        SlotAction::Move { index, target, gimmick } => {
            let Some(active) = &view.own.active[slot] else { return Action::Pass };
            let id = match &active.moves {
                OwnMoves::Struggle => mv::STRUGGLE,
                OwnMoves::Recharge => return Action::Pass,
                OwnMoves::Locked(id) => *id,
                OwnMoves::Moves(moves) => match moves.get(usize::from(index)) {
                    Some(own) => own.id,
                    None => return Action::Pass,
                },
            };
            let target = target.map(|target| match target {
                Target::Foe(slot) => Place { side: FOE, slot: usize::from(slot) },
                Target::Ally(slot) => Place { side: MINE, slot: usize::from(slot) },
            });
            Action::Move {
                id,
                target,
                tera: gimmick == Some(pikapro::Gimmick::Terastallize),
                mega: gimmick == Some(pikapro::Gimmick::MegaEvolve),
            }
        }
    }
}

impl Policy for Planner {
    fn choose(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Choice {
        let moving = match legal.request() {
            Request::Move => true,
            Request::ForceSwitch { .. } => false,
            _ => return self.fallback.choose(view, legal, rng),
        };
        let mut candidates: Vec<Candidate> = legal
            .joint()
            .into_iter()
            .filter_map(|choice| {
                let Choice::Actions(actions) = choice else { return None };
                let joint = [translate(view, 0, actions[0]), translate(view, 1, actions[1])];
                Some(Candidate { choice, joint, total: 0.0 })
            })
            .collect();
        if candidates.is_empty() {
            return self.fallback.choose(view, legal, rng);
        }
        let dex = view.public.config.dex;
        let start = Instant::now();
        let base = u64::from(rng.random(u32::MAX)) << 32;
        let mut scenario = 0;
        let mut foreseen: Vec<(World, Option<Sheet<'_>>, Joint)> = Vec::new();
        let mut searches = 0;
        'search: for (round, (keep, battles)) in self.effort.rounds.into_iter().enumerate() {
            candidates.sort_by(|a, b| b.total.partial_cmp(&a.total).unwrap_or(Ordering::Equal));
            candidates.truncate(keep);
            if candidates.len() == 1 {
                break;
            }
            for _ in 0..battles {
                let mut dice = BattleRng::new(Seed::fast(base + scenario));
                scenario += 1;
                let drawn;
                let (world, sheet, reply) = if moving && self.effort.foreseen > 0 && self.style.foresees(scenario) {
                    let at = searches % self.effort.foreseen;
                    searches += 1;
                    if at == foreseen.len() {
                        let world = World::imagine(view, &self.prior, self.style.strict(), &mut dice);
                        let sheet = self.net.as_ref().map(|net| net.sheet(&world, dex));
                        let expected = (!matches!(self.style, Style::Search | Style::Foresight))
                            .then(|| self.searched(&world, dex, sheet.as_ref(), MINE, None, &mut dice));
                        let reply = self.searched(&world, dex, sheet.as_ref(), FOE, expected, &mut dice);
                        foreseen.push((world, sheet, reply));
                    }
                    let (world, sheet, reply) = &foreseen[at];
                    (*world, sheet.as_ref(), Some(*reply))
                } else {
                    let world = World::imagine(view, &self.prior, self.style.strict(), &mut dice);
                    let reply = moving.then(|| playout::choose(&world, dex, FOE, &mut dice));
                    drawn = self.net.as_ref().map(|net| net.sheet(&world, dex));
                    (world, drawn.as_ref(), reply)
                };
                for candidate in &mut candidates {
                    let mut roll = dice.clone();
                    let after = aftermath(world, dex, candidate.joint, reply, &mut roll);
                    candidate.total += if round < self.later_from {
                        self.rate(after, dex, sheet, &mut roll)
                    } else {
                        self.outlook(after, dex, sheet, &mut roll)
                    };
                }
                if start.elapsed() >= self.budget {
                    break 'search;
                }
            }
        }
        candidates
            .into_iter()
            .max_by(|a, b| a.total.partial_cmp(&b.total).unwrap_or(Ordering::Equal))
            .map_or_else(|| self.fallback.choose(view, legal, rng), |best| best.choice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effort_parses_valid_specs_and_rejects_bad_ones() {
        let parsed = Effort::parse("18_allx6.24x10.8x16.3x24_allx2.8x4.3x8").unwrap();
        assert_eq!(parsed.foreseen, 18);
        assert_eq!(parsed.rounds, [(usize::MAX, 6), (24, 10), (8, 16), (3, 24)]);
        assert_eq!(parsed.replies, [(usize::MAX, 2), (8, 4), (3, 8)]);
        assert!(Effort::parse("18_allx6.24x10_allx2.8x4.3x8").is_err());
        assert!(Effort::parse("18_allx6.24x10.8x16.3x24").is_err());
        assert!(Effort::parse("bad_allx6.24x10.8x16.3x24_allx2.8x4.3x8").is_err());
        assert!(Effort::parse("18_all.24x10.8x16.3x24_allx2.8x4.3x8").is_err());
    }
}
