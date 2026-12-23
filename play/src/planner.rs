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
use pikapro_protocol::choice::format_choice;
use pikapro_rl::policy::Policy;
use pikapro_teams::random_battle::RandomBattle;
use pikapro_view::OwnMoves;
use pikapro_view::PlayerView;

use crate::contract::Faint;
use crate::contract::Opinion;
use crate::contract::RatedOption;

mod damage;
#[cfg(test)]
mod drift;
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

/// Fresh imagined battles in which a review compares the played actions with others.
const REVIEW_BATTLES: u32 = 400;
/// Other joint actions a review compares with the played one.
const REVIEW_ALTERNATIVES: usize = 3;
/// The smallest estimated gain a review calls a disagreement.
const REVIEW_GAIN: f32 = 0.05;
/// Turns played on after the one being decided.
const TURNS_AHEAD: usize = 2;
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
    /// As `Strategist`, in worlds that follow the rules more closely; see [`World::strict`].
    Mastermind,
}

impl Style {
    /// Whether the foe searches in the imagined battle numbered `scenario`, counting from 1.
    fn foresees(self, scenario: u64) -> bool {
        match self {
            Self::Search => false,
            Self::Foresight | Self::Tactician => scenario % 2 == 1,
            Self::Strategist | Self::Mastermind => scenario % 4 != 3,
        }
    }

    fn strict(self) -> bool {
        self == Self::Mastermind
    }

    fn effort(self) -> Effort {
        match self {
            Self::Search | Self::Foresight | Self::Tactician => Effort {
                rounds: [(usize::MAX, 24), (48, 72), (16, 200), (6, 500)],
                foreseen: 40,
                replies: REPLY_ROUNDS, share: 3, further: 0, trust: 0.0, inner: 1,
            },
            Self::Strategist | Self::Mastermind => Effort {
                rounds: [(usize::MAX, 6), (48, 18), (16, 50), (6, 125)],
                foreseen: 120,
                replies: REPLY_ROUNDS, share: 3, further: 0, trust: 0.0, inner: 1,
            },
        }
    }
}

/// How much a decision tries.
#[derive(Clone, Copy, Debug)]
struct Effort {
    /// How many joint actions are kept, and in how many more battles each is tried.
    rounds: [(usize, u32); 4],
    /// In how many different battles the foe is imagined to search.
    foreseen: usize,
    /// The same as `rounds` for the foe's joint actions, when the foe searches too.
    replies: [(usize, u32); 3],
    /// Of four battles, how many the foe searches in.
    share: u64,
    /// Turns of simple play before the rating, and how much that later rating counts.
    further: usize,
    trust: f32,
    inner: usize,
}

pub struct Planner {
    prior: Prior,
    fallback: Arc<dyn Policy>,
    budget: Duration,
    style: Style,
    weights: Weights,
    effort: Effort,
    net: Option<Net>,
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

/// An imagined battle, what the foe does in it, and the dice for the turn.
struct Scene {
    world: World,
    /// Absent when only replacements are sent out.
    reply: Option<Joint>,
    dice: BattleRng,
}

/// Imagined battles that agree with `view`, in a fixed order for each `base`.
struct Scenes<'a> {
    planner: &'a Planner,
    view: &'a PlayerView<'a>,
    moving: bool,
    base: u64,
    drawn: u64,
    foreseen: Vec<(World, Joint)>,
    searches: usize,
    /// How many different battles the foe searches in before they come round again.
    distinct: usize,
}

impl Scenes<'_> {
    fn next(&mut self) -> Scene {
        let Self { planner, view, .. } = *self;
        let dex = view.public.config.dex;
        let strict = planner.style.strict();
        let mut dice = BattleRng::new(Seed::fast(self.base + self.drawn));
        self.drawn += 1;
        if self.moving && (if planner.style.strict() { self.drawn % 4 < planner.effort.share } else { planner.style.foresees(self.drawn) }) {
            let at = self.searches % self.distinct;
            self.searches += 1;
            if at == self.foreseen.len() {
                let world = World::imagine(view, &planner.prior, strict, &mut dice);
                let expected = matches!(planner.style, Style::Tactician | Style::Strategist | Style::Mastermind)
                    .then(|| planner.searched(&world, dex, MINE, None, &mut dice));
                self.foreseen.push((world, planner.searched(&world, dex, FOE, expected, &mut dice)));
            }
            let (world, reply) = self.foreseen[at];
            return Scene { world, reply: Some(reply), dice };
        }
        let world = World::imagine(view, &planner.prior, strict, &mut dice);
        let reply = self.moving.then(|| playout::choose(&world, dex, FOE, &mut dice));
        Scene { world, reply, dice }
    }
}

/// How one joint action does over the battles of a review.
struct Rated {
    choice: Choice,
    joint: Joint,
    chance: f32,
    /// The sums of its lead over the played action and of that lead's square.
    lead: f32,
    lead_squared: f32,
    faints: [[u32; world::TEAM]; 2],
}

impl Planner {
    /// `fallback` answers what is not a move or a switch. Past `budget` a decision settles for
    /// the battles imagined so far.
    pub fn new(dex: &Dex, format: RandomBattle, fallback: Arc<dyn Policy>, budget: Duration, style: Style) -> Self {
        let net = match style {
            Style::Strategist => Some(Net::strategist(dex)),
            Style::Mastermind => Some(Net::mastermind(dex)),
            Style::Search | Style::Foresight | Style::Tactician => None,
        };
        Self { prior: Prior::new(dex, format), fallback, budget, style, weights: judge::WEIGHTS, effort: style.effort(), net }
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
        inner: bool,
    ) -> f32 {
        self.rate(aftermath(world, dex, joint, reply, rng), dex, sheet, rng, inner)
    }

    /// The planner's chance to win from `world`, as this style estimates it.
    fn rate(&self, mut world: World, dex: &Dex, sheet: Option<&Sheet<'_>>, rng: &mut BattleRng, inner: bool) -> f32 {
        if let Some(sheet) = sheet {
            let now = playout::decided(&world).unwrap_or_else(|| sheet.chance(&world, dex));
            if self.effort.further == 0 || (inner && self.effort.inner == 0) || world.squads.iter().any(world::Squad::beaten) {
                return now;
            }
            for _ in 0..self.effort.further {
                if world.squads.iter().any(world::Squad::beaten) {
                    break;
                }
                let joints = [playout::choose(&world, dex, MINE, rng), playout::choose(&world, dex, FOE, rng)];
                turn::play(&mut world, dex, joints, rng);
            }
            let later = playout::decided(&world).unwrap_or_else(|| sheet.chance(&world, dex));
            return now + self.effort.trust * (later - now);
        }
        if self.style == Style::Tactician {
            return judge::chance(&world, dex, &self.weights);
        }
        for _ in 0..TURNS_AHEAD {
            if world.squads.iter().any(world::Squad::beaten) {
                break;
            }
            let joints = [playout::choose(&world, dex, MINE, rng), playout::choose(&world, dex, FOE, rng)];
            turn::play(&mut world, dex, joints, rng);
        }
        playout::value(&world)
    }

    /// What `side` does in `world` if it tries its likely joint actions against simple play, with
    /// the other side doing `expected` in half of the battles.
    fn searched(&self, world: &World, dex: &Dex, side: usize, expected: Option<Joint>, rng: &mut BattleRng) -> Joint {
        let sheet = self.net.as_ref().map(|net| net.sheet(world, dex));
        let sheet = sheet.as_ref();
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
                        *total += self.imagine(*world, dex, sheet, *joint, Some(other), &mut dice.clone(), true);
                    } else {
                        *total -= self.imagine(*world, dex, sheet, other, Some(*joint), &mut dice.clone(), true);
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
            Action::Move { id, target, tera: gimmick.is_some() }
        }
    }
}

/// `world` after `joint`, and after the foe's `reply` unless only replacements are sent out.
fn aftermath(mut world: World, dex: &Dex, joint: Joint, reply: Option<Joint>, rng: &mut BattleRng) -> World {
    if let Some(reply) = reply {
        turn::play(&mut world, dex, [joint, reply], rng);
        return world;
    }
    for (slot, action) in joint.into_iter().enumerate() {
        if let Action::Switch(index) = action {
            turn::switch_in(&mut world, dex, Place { side: MINE, slot }, index);
        }
    }
    turn::replace_fainted(&mut world, dex, rng);
    world
}

/// The joint actions to choose from, and whether they are moves rather than replacements. `None` if
/// the request asks for something else.
fn candidates(view: &PlayerView<'_>, legal: &LegalActions) -> Option<(bool, Vec<Candidate>)> {
    let moving = match legal.request() {
        Request::Move => true,
        Request::ForceSwitch { .. } => false,
        _ => return None,
    };
    let candidates: Vec<Candidate> =
        legal.joint().into_iter().filter_map(|choice| Candidate::new(view, choice)).collect();
    (!candidates.is_empty()).then_some((moving, candidates))
}

impl Candidate {
    fn new(view: &PlayerView<'_>, choice: Choice) -> Option<Self> {
        let Choice::Actions(actions) = choice else { return None };
        let joint = [translate(view, 0, actions[0]), translate(view, 1, actions[1])];
        Some(Self { choice, joint, total: 0.0 })
    }
}

impl Planner {
    fn scenes<'a>(&'a self, view: &'a PlayerView<'a>, moving: bool, distinct: usize, rng: &mut BattleRng) -> Scenes<'a> {
        Scenes {
            planner: self,
            view,
            moving,
            base: u64::from(rng.random(u32::MAX)) << 32,
            drawn: 0,
            foreseen: Vec::new(),
            searches: 0,
            distinct,
        }
    }

    /// Narrows `candidates` down to the few that do best, with the best one last.
    fn search(&self, scenes: &mut Scenes<'_>, mut candidates: Vec<Candidate>) -> Vec<Candidate> {
        let dex = scenes.view.public.config.dex;
        let start = Instant::now();
        'search: for (keep, battles) in self.effort.rounds {
            candidates.sort_by(|a, b| b.total.partial_cmp(&a.total).unwrap_or(Ordering::Equal));
            candidates.truncate(keep);
            if candidates.len() == 1 {
                break;
            }
            for _ in 0..battles {
                let Scene { world, reply, dice } = scenes.next();
                let sheet = self.net.as_ref().map(|net| net.sheet(&world, dex));
                for candidate in &mut candidates {
                    candidate.total += self.imagine(world, dex, sheet.as_ref(), candidate.joint, reply, &mut dice.clone(), false);
                }
                if start.elapsed() >= self.budget {
                    break 'search;
                }
            }
        }
        candidates.sort_by(|a, b| a.total.partial_cmp(&b.total).unwrap_or(Ordering::Equal));
        candidates
    }

    /// What this planner makes of `played`, from what the player could see. `None` if it has no opinion
    /// on such a choice.
    ///
    /// The planner first searches as it does in play. Then it tries the played actions and the best
    /// others in fresh battles, so that no action is flattered by the luck that got it chosen.
    pub fn review(
        &self,
        view: &PlayerView<'_>,
        legal: &LegalActions,
        played: Choice,
        rng: &mut BattleRng,
    ) -> Option<Opinion> {
        let (moving, candidates) = candidates(view, legal)?;
        let played = Candidate::new(view, played)?;
        let mut options = vec![played];
        let mut own_choice = None;
        for found in self.search(&mut self.scenes(view, moving, self.effort.foreseen, rng), candidates).into_iter().rev() {
            own_choice.get_or_insert(found.joint);
            if options.len() <= REVIEW_ALTERNATIVES && options.iter().all(|option| option.joint != found.joint) {
                options.push(found);
            }
        }
        let options = self.compare(self.scenes(view, moving, usize::MAX, rng), options);
        let battles = REVIEW_BATTLES as f32;
        let margin = |option: &Rated| {
            let mean = option.lead / battles;
            1.96 * ((option.lead_squared / battles - mean * mean).max(0.0) / battles).sqrt()
        };
        let disagrees = options.iter().skip(1).any(|option| {
            let gain = option.lead / battles;
            Some(option.joint) == own_choice && gain >= REVIEW_GAIN && gain > margin(option)
        });
        let active = usize::from(view.public.config.active);
        let options = options
            .iter()
            .map(|option| RatedOption {
                choice: format_choice(&option.choice, active),
                chance: option.chance / battles,
                margin: margin(option),
                faints: faints(view, option),
            })
            .collect();
        Some(Opinion { options, battles: REVIEW_BATTLES, disagrees })
    }

    fn compare(&self, mut scenes: Scenes<'_>, options: Vec<Candidate>) -> Vec<Rated> {
        let dex = scenes.view.public.config.dex;
        let mut rated: Vec<Rated> = options
            .into_iter()
            .map(|Candidate { choice, joint, .. }| Rated {
                choice,
                joint,
                chance: 0.0,
                lead: 0.0,
                lead_squared: 0.0,
                faints: Default::default(),
            })
            .collect();
        for _ in 0..REVIEW_BATTLES {
            let Scene { world, reply, dice } = scenes.next();
            let sheet = self.net.as_ref().map(|net| net.sheet(&world, dex));
            let mut played = None;
            for option in &mut rated {
                let mut dice = dice.clone();
                let after = aftermath(world, dex, option.joint, reply, &mut dice);
                for (side, counts) in option.faints.iter_mut().enumerate() {
                    let pairs = world.squads[side].fighters.iter().zip(&after.squads[side].fighters);
                    for (count, (before, after)) in counts.iter_mut().zip(pairs) {
                        *count += u32::from(before.standing() && !after.standing());
                    }
                }
                let chance = self.rate(after, dex, sheet.as_ref(), &mut dice, false);
                let lead = chance - *played.get_or_insert(chance);
                option.chance += chance;
                option.lead += lead;
                option.lead_squared += lead * lead;
            }
        }
        rated
    }
}

/// How often each Pokémon the player knows of faints this turn, leaving out those that never do.
fn faints(view: &PlayerView<'_>, option: &Rated) -> Vec<Faint> {
    let dex = view.public.config.dex;
    let own = view.own.mons.iter().map(|mon| mon.species).zip(option.faints[MINE]).map(|seen| (true, seen));
    let foes = view.foe_side().mons.iter().map(|mon| mon.species).zip(option.faints[FOE]).map(|seen| (false, seen));
    own.chain(foes)
        .filter(|(_, (_, count))| *count > 0)
        .map(|(own, (species, count))| Faint {
            own,
            pokemon: dex.species(species).name.into(),
            chance: count as f32 / REVIEW_BATTLES as f32,
        })
        .collect()
}

impl Policy for Planner {
    fn choose(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Choice {
        let Some((moving, candidates)) = candidates(view, legal) else {
            return self.fallback.choose(view, legal, rng);
        };
        let mut scenes = self.scenes(view, moving, self.effort.foreseen, rng);
        self.search(&mut scenes, candidates)
            .pop()
            .map_or_else(|| self.fallback.choose(view, legal, rng), |best| best.choice)
    }
}
