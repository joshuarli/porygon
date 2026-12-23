//! A small network that rates a position from every Pokémon on both teams.
//!
//! Each Pokémon's set is looked up once per imagined battle and its condition is added at each
//! position. The Pokémon of a side are then summed, those on the field apart from those that wait.

use std::array;

use pikapro::data::Dex;
use pikapro::state::Terrain;
use pikapro::state::Weather;
use pikapro::util::StackVec;
use pikapro_view::StatusKind;

use super::damage;
use super::damage::Place;
use super::judge;
use super::world::FOE;
use super::world::Fighter;
use super::world::MINE;
use super::world::TEAM;
use super::world::World;

/// How much of the first layer a Pokémon's set reaches. Its condition reaches all of it.
pub const SET: usize = 12;
pub const WIDTH: usize = 32;
pub const DEEP: usize = 32;
/// What is told of each Pokémon's condition.
pub const STATE: usize = 41;
/// What is told of each side.
pub const SIDE: usize = 9;
/// What is told of the field.
pub const FIELD: usize = 11;
pub const HALF: usize = 2 * WIDTH + SIDE;
pub const JOINED: usize = 2 * HALF + FIELD;

pub type Row = [f32; WIDTH];

/// Where the rows for abilities, items, Tera types and moves start; species come first.
#[derive(Clone, Copy, Debug)]
pub struct Tables {
    ability: usize,
    item: usize,
    tera: usize,
    moves: usize,
    pub rows: usize,
}

impl Tables {
    pub fn new(dex: &Dex) -> Self {
        let ability = dex.species.len();
        let item = ability + dex.abilities.len();
        let tera = item + dex.items.len();
        let moves = tera + 19;
        Self { ability, item, tera, moves, rows: moves + dex.moves.len() }
    }

    /// The rows that describe a set.
    pub fn of(&self, fighter: &Fighter) -> StackVec<u16, 8> {
        let mut rows = StackVec::new();
        rows.push(fighter.species.index() as u16);
        rows.push((self.ability + fighter.ability.index()) as u16);
        if let Some(item) = fighter.item {
            rows.push((self.item + item.index()) as u16);
        }
        rows.push((self.tera + fighter.tera_type as usize) as u16);
        for id in fighter.moves.iter() {
            rows.push((self.moves + id.index()) as u16);
        }
        rows
    }
}

/// A position as the network reads it.
#[derive(Clone, Debug)]
pub struct Seen {
    pub states: [[[f32; STATE]; TEAM]; 2],
    /// Whether each Pokémon stands, and whether it is on the field.
    pub places: [[Option<bool>; TEAM]; 2],
    pub sides: [[f32; SIDE]; 2],
    pub field: [f32; FIELD],
    pub leads: judge::Weights,
}

fn flag(set: bool) -> f32 {
    f32::from(u8::from(set))
}

fn condition(fighter: &Fighter, on_field: bool, tera_open: bool, strict: bool) -> [f32; STATE] {
    let mut state = [0.0; STATE];
    let has = |kind| flag(fighter.status == kind);
    state[0] = 1.0;
    state[1] = fighter.hp / fighter.max_hp;
    state[2] = flag(on_field);
    state[3] = has(StatusKind::Sleep) + has(StatusKind::Freeze);
    state[4] = has(StatusKind::Poison);
    state[5] = has(StatusKind::Toxic);
    state[6] = has(StatusKind::Burn);
    state[7] = has(StatusKind::Paralysis);
    for (at, stage) in fighter.boosts.iter().enumerate() {
        state[8 + at] = f32::from(*stage) / 3.0;
    }
    state[13] = flag(fighter.terastallized);
    state[14] = flag(tera_open);
    state[15] = flag(fighter.item.is_some());
    if on_field {
        state[16] = flag(if strict { fighter.opening } else { fighter.fresh });
        state[17] = flag(fighter.protect_chain > 0);
        state[18] = fighter.substitute / fighter.max_hp;
        state[19] = flag(fighter.taunt > 0);
        state[20] = flag(fighter.recharging);
        state[21] = flag(if strict { fighter.moved } else { fighter.locked.is_some() });
        state[22] = flag(fighter.seeded);
        state[23] = flag(fighter.confused);
        state[24] = flag(fighter.drowsy);
    }
    state
}

/// What each Pokémon would do to each foe one on one, before stat stages and side conditions.
#[derive(Clone, Copy, Debug)]
pub struct Matchups {
    /// By side, attacker and target, in HP.
    damage: [[[f32; TEAM]; TEAM]; 2],
    speed: [[f32; TEAM]; 2],
}

impl Matchups {
    pub fn new(world: &World, dex: &Dex) -> Self {
        let mut matchups = Self { damage: [[[0.0; TEAM]; TEAM]; 2], speed: [[0.0; TEAM]; 2] };
        let mut alone = *world;
        for squad in &mut alone.squads {
            squad.tailwind = 0;
            squad.reflect = 0;
            squad.light_screen = 0;
            for fighter in squad.fighters.iter_mut() {
                fighter.boosts = [0; 5];
            }
        }
        let [mine, foes] = [MINE, FOE].map(|side| world.squads[side].fighters.len());
        for one in 0..mine {
            for other in 0..foes {
                alone.squads[MINE].active = [Some(one as u8), None];
                alone.squads[FOE].active = [Some(other as u8), None];
                let places = [MINE, FOE].map(|side| Place { side, slot: 0 });
                matchups.damage[MINE][one][other] = judge::best_damage(&alone, dex, places[MINE], places[FOE]);
                matchups.damage[FOE][other][one] = judge::best_damage(&alone, dex, places[FOE], places[MINE]);
                matchups.speed[MINE][one] = matchups.speed[MINE][one].max(damage::speed(&alone, places[MINE]));
                matchups.speed[FOE][other] = matchups.speed[FOE][other].max(damage::speed(&alone, places[FOE]));
            }
        }
        matchups
    }

    fn read(&self, world: &World, seen: &mut Seen) {
        let mut beats = [[[false; TEAM]; TEAM]; 2];
        let hits = |hp: f32, damage: f32| if damage > 0.0 { (hp / damage).ceil() } else { 99.0 };
        for (one, user) in world.squads[MINE].fighters.iter().enumerate().filter(|(_, fighter)| fighter.standing()) {
            for (other, foe) in world.squads[FOE].fighters.iter().enumerate().filter(|(_, foe)| foe.standing()) {
                let needs = hits(foe.hp, self.damage[MINE][one][other]);
                let has = hits(user.hp, self.damage[FOE][other][one]);
                let ahead = self.speed[MINE][one] - self.speed[FOE][other];
                let ahead = if world.trick_room == 0 { ahead } else { -ahead };
                beats[MINE][one][other] = needs < has || needs == has && needs < 99.0 && ahead > 0.0;
                beats[FOE][other][one] = has < needs || needs == has && needs < 99.0 && ahead < 0.0;
                for (side, at, dealt, taken, first) in [
                    (MINE, one, self.damage[MINE][one][other] / foe.hp, self.damage[FOE][other][one] / user.hp, ahead > 0.0),
                    (FOE, other, self.damage[FOE][other][one] / user.hp, self.damage[MINE][one][other] / foe.hp, ahead < 0.0),
                ] {
                    let state = &mut seen.states[side][at];
                    state[34] += dealt.min(1.0);
                    state[35] += flag(dealt >= 1.0);
                    state[36] += taken.min(1.0);
                    state[37] += flag(taken >= 1.0);
                    state[38] += flag(first);
                }
            }
        }
        let standing = [MINE, FOE].map(|side| seen.places[side].iter().flatten().count().max(1) as f32);
        for side in [MINE, FOE] {
            for foe in 0..TEAM {
                if seen.places[1 - side][foe].is_none() {
                    continue;
                }
                let answers = (0..TEAM).filter(|&at| beats[side][at][foe]).count();
                if answers == 0 {
                    seen.sides[side][8] += 1.0 / standing[1 - side];
                }
                for at in (0..TEAM).filter(|&at| beats[side][at][foe]) {
                    seen.states[side][at][39] += 1.0;
                    seen.states[side][at][40] += 1.0 / answers as f32;
                }
            }
            for state in &mut seen.states[side] {
                for cell in &mut state[34..40] {
                    *cell /= standing[1 - side];
                }
            }
        }
    }
}

/// Reads `world` for the network.
pub fn see(world: &World, dex: &Dex, matchups: &Matchups) -> Seen {
    let threats = judge::Threats::new(world, dex);
    let mut seen = Seen {
        states: [[[0.0; STATE]; TEAM]; 2],
        places: [[None; TEAM]; 2],
        sides: [[0.0; SIDE]; 2],
        field: [0.0; FIELD],
        leads: judge::leads(world, &threats),
    };
    for (side, squad) in world.squads.iter().enumerate() {
        for (at, fighter) in squad.fighters.iter().enumerate().filter(|(_, fighter)| fighter.standing()) {
            let on_field = squad.active.contains(&Some(at as u8));
            seen.places[side][at] = Some(on_field);
            seen.states[side][at] = condition(fighter, on_field, !squad.tera_used, world.strict);
        }
        seen.sides[side] = [
            f32::from(squad.tailwind) / 4.0,
            f32::from(squad.reflect) / 5.0,
            f32::from(squad.light_screen) / 5.0,
            flag(squad.stealth_rock),
            f32::from(squad.spikes) / 3.0,
            flag(squad.sticky_web),
            flag(!squad.tera_used),
            squad.fighters.iter().filter(|fighter| fighter.standing()).count() as f32 / 6.0,
            0.0,
        ];
    }
    for side in [MINE, FOE] {
        for slot in 0..world.slots {
            let Some(user) = world.squads[side].at(slot) else { continue };
            let speed = threats.speed[side][slot];
            let user_at = usize::from(world.squads[side].active[slot].unwrap_or(0));
            seen.states[side][user_at][33] = speed / 200.0;
            let mut shares: StackVec<f32, 2> = StackVec::new();
            for other in 0..world.slots {
                let Some(aimed) = world.squads[1 - side].at(other) else { continue };
                let share = (threats.damage[side][slot][other] / aimed.hp).min(1.5);
                shares.push(share);
                let ahead = threats.speed[1 - side][other] - speed;
                let first = if world.trick_room == 0 { ahead < 0.0 } else { ahead > 0.0 };
                let state = &mut seen.states[side][user_at];
                state[25] += flag(first) / 2.0;
                state[28] += flag(first && share >= 1.0) / 2.0;
                let aimed_at = usize::from(world.squads[1 - side].active[other].unwrap_or(0));
                let state = &mut seen.states[1 - side][aimed_at];
                state[29] = state[29].max(share);
                state[30] += share / 2.0;
                state[31] += flag(first && share >= 1.0) / 2.0;
            }
            let state = &mut seen.states[side][user_at];
            state[26] = shares.iter().copied().fold(0.0, f32::max);
            state[27] = shares.iter().copied().fold(1.5, f32::min);
            state[32] = f32::from(user.boosts.iter().any(|stage| *stage != 0));
        }
    }
    let field = &mut seen.field;
    field[0] = 1.0;
    field[1] = f32::from(world.trick_room) / 5.0;
    match world.weather {
        Some(Weather::Sun | Weather::HarshSun) => field[2] = 1.0,
        Some(Weather::Rain | Weather::HeavyRain) => field[3] = 1.0,
        Some(Weather::Sand) => field[4] = 1.0,
        Some(Weather::Snow) => field[5] = 1.0,
        _ => {}
    }
    match world.terrain {
        Some(Terrain::Electric) => field[6] = 1.0,
        Some(Terrain::Grassy) => field[7] = 1.0,
        Some(Terrain::Misty) => field[8] = 1.0,
        Some(Terrain::Psychic) => field[9] = 1.0,
        None => {}
    }
    field[10] = flag(world.gravity);
    matchups.read(world, &mut seen);
    seen
}

/// The rows of every set in a battle, added up.
pub type Rows = [[[f32; SET]; TEAM]; 2];

/// The cells of a condition that `Matchups` does not write.
const ALONE: usize = 34;

/// A Pokémon that waits: the first cells of its condition and what they give the first layer.
#[derive(Clone, Copy, Debug)]
pub struct Resting {
    cells: [f32; ALONE],
    sum: Row,
}

/// Every Pokémon as if it waited, by whether its side can still Terastallize.
pub type Bench = [[[Resting; 2]; TEAM]; 2];

/// What stays the same through an imagined battle.
#[derive(Clone, Debug)]
pub struct Sheet<'a> {
    net: &'a Net,
    rows: Rows,
    bench: Bench,
    matchups: Matchups,
}

impl Sheet<'_> {
    /// The planner's estimated chance of winning from `world`, a later position of the same battle.
    pub fn chance(&self, world: &World, dex: &Dex) -> f32 {
        chance(self.net.odds(&see(world, dex, &self.matchups), &self.rows, Some(&self.bench)))
    }
}

#[derive(Clone, Debug)]
pub struct Net {
    pub tables: Tables,
    pub sets: Vec<[f32; SET]>,
    pub states: [Row; STATE],
    pub joined: [[f32; DEEP]; JOINED],
    pub out: [f32; DEEP],
    pub leads: judge::Weights,
}

pub fn add<const N: usize>(sum: &mut [f32; N], row: &[f32; N], by: f32) {
    for (sum, cell) in sum.iter_mut().zip(row) {
        *sum += by * cell;
    }
}

/// `sum` and each row times its cell, added in order.
fn weigh<const N: usize, const M: usize>(mut sum: [f32; N], rows: &[[f32; N]; M], cells: &[f32; M], from: usize) -> [f32; N] {
    let mut used = [0u8; M];
    let mut count = 0;
    for (at, cell) in cells.iter().enumerate().skip(from) {
        used[count] = at as u8;
        count += usize::from(*cell != 0.0);
    }
    for &at in &used[..count] {
        let at = usize::from(at);
        add(&mut sum, &rows[at], cells[at]);
    }
    sum
}

/// The chance of winning, from 0 to 1, that `odds` in logs stand for.
pub fn chance(odds: f32) -> f32 {
    1.0 / (1.0 + (-odds).exp())
}

impl Net {
    /// Every weight in a fixed order.
    pub fn cells(&mut self) -> impl Iterator<Item = &mut f32> {
        self.sets.iter_mut().flatten()
            .chain(self.states.iter_mut().flatten())
            .chain(self.joined.iter_mut().flatten())
            .chain(&mut self.out)
            .chain(&mut self.leads)
    }

    pub fn zero(tables: Tables) -> Self {
        Self {
            tables,
            sets: vec![[0.0; SET]; tables.rows],
            states: [[0.0; WIDTH]; STATE],
            joined: [[0.0; DEEP]; JOINED],
            out: [0.0; DEEP],
            leads: [0.0; judge::FEATURES],
        }
    }

    /// Reads what `cells` lists, as little-endian numbers.
    ///
    /// # Panics
    ///
    /// Panics if `bytes` does not hold exactly one network for `dex`.
    pub fn parse(dex: &Dex, bytes: &[u8]) -> Self {
        let mut net = Self::zero(Tables::new(dex));
        assert_eq!(bytes.len(), 4 * net.cells().count(), "a network for this data and this shape");
        for (cell, bytes) in net.cells().zip(bytes.as_chunks().0) {
            *cell = f32::from_le_bytes(*bytes);
        }
        net
    }

    pub fn strategist(dex: &Dex) -> Self {
        Self::parse(dex, include_bytes!("strategist.net"))
    }

    pub fn mastermind(dex: &Dex) -> Self {
        Self::parse(dex, include_bytes!("mastermind.net"))
    }

    pub fn sheet(&self, world: &World, dex: &Dex) -> Sheet<'_> {
        let mut sheet = Rows::default();
        for (squad, rows) in world.squads.iter().zip(&mut sheet) {
            for (fighter, sum) in squad.fighters.iter().zip(rows) {
                for &row in self.tables.of(fighter).iter() {
                    add(sum, &self.sets[usize::from(row)], 1.0);
                }
            }
        }
        let bench = array::from_fn(|side| {
            array::from_fn(|at| {
                let fighter = world.squads[side].fighters.get(at).copied().unwrap_or_default();
                [false, true].map(|tera_open| {
                    let mut cells = condition(&fighter, false, tera_open, world.strict);
                    cells[ALONE..].fill(0.0);
                    let sum = weigh(self.start(&sheet, side, at), &self.states, &cells, 0);
                    Resting { cells: array::from_fn(|cell| cells[cell]), sum }
                })
            })
        });
        Sheet { net: self, rows: sheet, bench, matchups: Matchups::new(world, dex) }
    }

    fn start(&self, sheet: &Rows, side: usize, at: usize) -> Row {
        let mut sum = [0.0; WIDTH];
        sum[..SET].copy_from_slice(&sheet[side][at]);
        sum
    }

    /// The first layer's answer for each Pokémon and the sums the second layer reads.
    pub fn halves(&self, seen: &Seen, sheet: &Rows, bench: Option<&Bench>) -> ([[Row; TEAM]; 2], [[f32; HALF]; 2]) {
        let mut fighters = [[[0.0; WIDTH]; TEAM]; 2];
        let mut halves = [[0.0; HALF]; 2];
        for side in [MINE, FOE] {
            for at in 0..TEAM {
                let Some(on_field) = seen.places[side][at] else { continue };
                let state = &seen.states[side][at];
                let resting = bench
                    .map(|bench| &bench[side][at][usize::from(state[14] != 0.0)])
                    .filter(|resting| resting.cells == state[..ALONE]);
                let sum = match resting {
                    Some(resting) => weigh(resting.sum, &self.states, state, ALONE),
                    None => weigh(self.start(sheet, side, at), &self.states, state, 0),
                };
                let sum = sum.map(|cell| cell.max(0.0));
                let start = if on_field { 0 } else { WIDTH };
                for (total, cell) in halves[side][start..start + WIDTH].iter_mut().zip(sum) {
                    *total += cell;
                }
                fighters[side][at] = sum;
            }
            halves[side][2 * WIDTH..].copy_from_slice(&seen.sides[side]);
        }
        (fighters, halves)
    }

    /// What `side`'s second layer reads.
    pub fn join(seen: &Seen, halves: &[[f32; HALF]; 2], side: usize) -> [f32; JOINED] {
        array::from_fn(|at| {
            if at < HALF {
                halves[side][at]
            } else if at < 2 * HALF {
                halves[1 - side][at - HALF]
            } else {
                seen.field[at - 2 * HALF]
            }
        })
    }

    pub fn deep(&self, joined: &[f32; JOINED]) -> [f32; DEEP] {
        weigh([0.0; DEEP], &self.joined, joined, 0).map(|cell| cell.max(0.0))
    }

    /// The log odds that the planner's side wins.
    pub fn odds(&self, seen: &Seen, sheet: &Rows, bench: Option<&Bench>) -> f32 {
        let (_, halves) = self.halves(seen, sheet, bench);
        let side = |side| -> f32 {
            self.deep(&Self::join(seen, &halves, side)).iter().zip(&self.out).map(|(cell, weight)| cell * weight).sum()
        };
        let plain: f32 = seen.leads.iter().zip(&self.leads).map(|(lead, weight)| lead * weight).sum();
        plain + side(MINE) - side(FOE)
    }
}
