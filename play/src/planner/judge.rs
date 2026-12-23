//! The chance of winning a position, from weights fitted to the results of self-play.

use std::array;
use std::cmp::Ordering;

use pikapro::data::Dex;
use pikapro_view::StatusKind;

use super::damage;
use super::damage::Place;
use super::playout;
use super::turn;
use super::world::FOE;
use super::world::MINE;
use super::world::World;

/// What one side has. The first two entries, how many Pokémon stand and their summed HP, also count
/// as shares of what both sides have left.
type Traits = [f32; 16];
const SHARES: usize = 2;
pub const FEATURES: usize = 16 + SHARES;
pub type Weights = [f32; FEATURES];

/// What `cargo test --release --lib fit_weights -- --ignored --nocapture` prints last.
pub const WEIGHTS: Weights = [
    -0.008, 0.638, -0.612, -0.125, -0.330, -0.354, 0.729, 0.164, 0.212,
    0.051, 0.121, -0.165, -0.052, 0.159, 0.147, 0.214, 2.135, 2.118,
];

pub fn best_damage(world: &World, dex: &Dex, from: Place, at: Place) -> f32 {
    let (Some(user), Some(aimed)) = (world.squads[from.side].at(from.slot), world.squads[at.side].at(at.slot)) else {
        return 0.0;
    };
    let expected = |&id| {
        damage::hit(world, dex, from, at, id, false).damage * damage::accuracy(world, user, aimed, id, dex.move_(id))
    };
    user.moves.iter().map(expected).fold(0.0, f32::max)
}

/// What the Pokémon on the field threaten, by side and slot.
pub struct Threats {
    /// To each foe on the field, by its slot, in HP.
    pub damage: [[[f32; 2]; 2]; 2],
    pub speed: [[f32; 2]; 2],
}

impl Threats {
    pub fn new(world: &World, dex: &Dex) -> Self {
        let mut threats = Self { damage: [[[0.0; 2]; 2]; 2], speed: [[0.0; 2]; 2] };
        for side in [MINE, FOE] {
            for slot in 0..world.slots {
                let from = Place { side, slot };
                if world.squads[side].at(slot).is_none() {
                    continue;
                }
                threats.speed[side][slot] = damage::speed(world, from);
                for (other, damage) in threats.damage[side][slot].iter_mut().enumerate().take(world.slots) {
                    *damage = best_damage(world, dex, from, Place { side: 1 - side, slot: other });
                }
            }
        }
        threats
    }
}

fn traits(world: &World, threats: &Threats, side: usize) -> Traits {
    let squad = &world.squads[side];
    let standing = || squad.fighters.iter().filter(|fighter| fighter.standing());
    let count = standing().count() as f32;
    let health: f32 = standing().map(|fighter| fighter.hp / fighter.max_hp).sum();
    let ailing = |kinds: &[StatusKind]| standing().filter(|fighter| kinds.contains(&fighter.status)).count() as f32;
    let active = || (0..world.slots).filter_map(|slot| squad.at(slot));
    let bench = squad.bench().count() as f32;
    let on_entry = |set: bool| if set { bench } else { 0.0 };
    let moves_first = if world.trick_room == 0 { Ordering::Greater } else { Ordering::Less };
    let [mut removed, mut beaten, mut beaten_first] = [0.0; 3];
    for slot in 0..world.slots {
        let Some(aimed) = world.squads[1 - side].at(slot) else { continue };
        let [mut together, mut first] = [0.0; 2];
        for from in 0..world.slots {
            let damage = threats.damage[side][from][slot];
            together += damage;
            if threats.speed[side][from].total_cmp(&threats.speed[1 - side][slot]) == moves_first {
                first += damage;
            }
        }
        removed += together.min(aimed.hp) / aimed.max_hp;
        beaten += f32::from(together >= aimed.hp);
        beaten_first += f32::from(first >= aimed.hp);
    }
    [
        count,
        health,
        ailing(&[StatusKind::Sleep, StatusKind::Freeze]),
        ailing(&[StatusKind::Poison, StatusKind::Toxic]),
        ailing(&[StatusKind::Burn]),
        ailing(&[StatusKind::Paralysis]),
        active().count() as f32,
        active().map(|fighter| turn::boost_worth(fighter).clamp(-4.0, 4.0)).sum(),
        f32::from(!squad.tera_used),
        f32::from(squad.tailwind),
        f32::from(squad.reflect + squad.light_screen),
        on_entry(squad.stealth_rock),
        on_entry(squad.sticky_web),
        removed,
        beaten,
        beaten_first,
    ]
}

/// How far the planner's side is ahead of the foe in each respect.
pub fn leads(world: &World, threats: &Threats) -> Weights {
    let [mine, foe] = [MINE, FOE].map(|side| traits(world, threats, side));
    array::from_fn(|at| match at.checked_sub(mine.len()) {
        None => mine[at] - foe[at],
        Some(at) => (mine[at] - foe[at]) / (mine[at] + foe[at]).max(0.1),
    })
}

/// The planner's estimated chance of winning, from 0 to 1.
pub fn chance(world: &World, dex: &Dex, weights: &Weights) -> f32 {
    playout::decided(world).unwrap_or_else(|| {
        let lead: f32 = leads(world, &Threats::new(world, dex)).iter().zip(weights).map(|(lead, weight)| lead * weight).sum();
        1.0 / (1.0 + (-lead).exp())
    })
}
