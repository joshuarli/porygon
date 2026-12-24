//! What the planner believes about a battle: its own side as its request shows it, the foe as the
//! public log shows it, and a guess at everything the log does not show.

use std::collections::HashMap;

use pikapro::BattleRng;
use pikapro::Seed;
use pikapro::data::AbilityId;
use pikapro::data::Dex;
use pikapro::data::ItemId;
use pikapro::data::MoveId;
use pikapro::data::Nature;
use pikapro::data::SpeciesId;
use pikapro::data::Stat;
use pikapro::data::Type;
use pikapro::data::gen9::items as item;
use pikapro::state::SideCondition;
use pikapro::state::Terrain;
use pikapro::state::Weather;
use pikapro::stats::calc_stat;
use pikapro::util::StackVec;
use pikapro_teams::random_battle;
use pikapro_teams::random_battle::RandomBattle;
use pikapro_teams::random_battle::RandomSet;
use pikapro_view::ActiveView;
use pikapro_view::ItemState;
use pikapro_view::MonView;
use pikapro_view::OwnMon;
use pikapro_view::PlayerView;
use pikapro_view::PublicSide;
use pikapro_view::PublicVolatiles;
use pikapro_view::StatusKind;

pub const TEAM: usize = 6;
pub const MINE: usize = 0;
pub const FOE: usize = 1;

/// Generated teams the prior is counted from: about sixty sets for each species.
const PRIOR_TEAMS: u64 = 6_000;
/// Conditions of unknown remaining length are given this many turns in all.
const CONDITION_TURNS: u8 = 5;
const TAILWIND_TURNS: u8 = 4;

#[derive(Clone, Copy, Debug)]
pub struct Fighter {
    pub species: SpeciesId,
    pub level: u8,
    pub types: [Option<Type>; 3],
    pub tera_type: Type,
    pub terastallized: bool,
    pub hp: f32,
    pub max_hp: f32,
    /// Attack, Defense, Special Attack, Special Defense and Speed before stages.
    pub stats: [f32; 5],
    pub boosts: [i8; 5],
    pub status: StatusKind,
    pub status_turns: u8,
    pub item: Option<ItemId>,
    pub ability: AbilityId,
    pub moves: StackVec<MoveId, 4>,
    pub locked: Option<MoveId>,
    pub substitute: f32,
    pub protect_chain: u8,
    /// It has not had a full turn on the field.
    pub fresh: bool,
    /// This is the first turn it can move in since it came out.
    pub opening: bool,
    /// It has used a move since it came out.
    pub moved: bool,
    pub recharging: bool,
    pub taunt: u8,
    pub seeded: bool,
    pub confused: bool,
    pub drowsy: bool,
    /// It will be drowsy next turn.
    pub yawned: bool,
    /// Champions: it has Mega Evolved and stays in its Mega forme.
    pub mega_forme: bool,
}

impl Default for Fighter {
    fn default() -> Self {
        Self {
            species: SpeciesId::default(),
            level: 1,
            types: [None; 3],
            tera_type: Type::Normal,
            terastallized: false,
            hp: 0.0,
            max_hp: 1.0,
            stats: [1.0; 5],
            boosts: [0; 5],
            status: StatusKind::None,
            status_turns: 0,
            item: None,
            ability: AbilityId::NONE,
            moves: StackVec::new(),
            locked: None,
            substitute: 0.0,
            protect_chain: 0,
            fresh: true,
            opening: true,
            moved: false,
            recharging: false,
            taunt: 0,
            seeded: false,
            confused: false,
            drowsy: false,
            yawned: false,
            mega_forme: false,
        }
    }
}

impl Fighter {
    pub fn standing(&self) -> bool {
        self.hp > 0.0
    }

    pub fn has_type(&self, ty: Type) -> bool {
        self.types.contains(&Some(ty))
    }

    pub fn terastallize(&mut self) {
        self.terastallized = true;
        if self.tera_type != Type::Stellar {
            self.types = [Some(self.tera_type), None, None];
        }
    }

    /// Forgets what leaving the field ends.
    pub fn leave(&mut self, dex: &Dex) {
        self.boosts = [0; 5];
        self.locked = None;
        self.substitute = 0.0;
        self.protect_chain = 0;
        self.fresh = true;
        self.opening = true;
        self.moved = false;
        self.recharging = false;
        self.taunt = 0;
        self.seeded = false;
        self.confused = false;
        self.drowsy = false;
        self.yawned = false;
        if !self.terastallized && !self.mega_forme {
            self.types = species_types(dex, self.species);
        }
    }

    /// Whether this fighter's held item Mega Evolves its species.
    pub fn can_mega(&self, dex: &Dex) -> bool {
        mega_species(dex, self).is_some()
    }

    /// Mega Evolves with its held item, keeping its investment: each stat is
    /// re-derived from the Mega forme's base stats with the investment the
    /// current stat implies, since a fighter stores no set of its own.
    pub fn mega_evolve(&mut self, dex: &Dex) {
        let Some(mega) = mega_species(dex, self) else { return };
        let (before, after) = (dex.species(self.species).base_stats, dex.species(mega).base_stats);
        let shifted = |stat: Stat, value: f32| {
            let ev = (0u8..=252).step_by(4).min_by(|&a, &b| {
                let error = |ev: u8| {
                    (f32::from(calc_stat(stat, before[stat], 31, ev, self.level, Nature::default())) - value).abs()
                };
                error(a).total_cmp(&error(b))
            });
            let ev = ev.unwrap_or(0);
            f32::from(calc_stat(stat, after[stat], 31, ev, self.level, Nature::default()))
                + (value - f32::from(calc_stat(stat, before[stat], 31, ev, self.level, Nature::default())))
        };
        let ratio = self.max_hp / shifted(Stat::Hp, self.max_hp).max(1.0);
        self.hp *= ratio;
        self.max_hp *= ratio;
        for (slot, stat) in [Stat::Atk, Stat::Def, Stat::SpA, Stat::SpD, Stat::Spe].into_iter().enumerate() {
            self.stats[slot] = shifted(stat, self.stats[slot]);
        }
        self.species = mega;
        self.types = species_types(dex, mega);
        self.ability = dex.species(mega).abilities.primary;
        self.mega_forme = true;
    }

    fn generated(dex: &Dex, set: &RandomSet) -> Self {
        let base = dex.species(set.species).base_stats;
        let stat = |stat: Stat| {
            f32::from(calc_stat(stat, base[stat], set.ivs[stat], set.evs[stat], set.level, Nature::default()))
        };
        let max_hp = dex.species(set.species).max_hp.map_or_else(|| stat(Stat::Hp), f32::from);
        let mut moves = StackVec::new();
        for &id in set.moves.iter().take(4) {
            moves.push(id);
        }
        Self {
            species: set.species,
            level: set.level,
            types: species_types(dex, set.species),
            tera_type: set.tera_type,
            hp: max_hp,
            max_hp,
            stats: [Stat::Atk, Stat::Def, Stat::SpA, Stat::SpD, Stat::Spe].map(stat),
            item: set.item,
            ability: set.ability,
            moves,
            ..Self::default()
        }
    }

    fn from_set(dex: &Dex, set: &pikapro::PokemonSet) -> Self {
        let base = dex.species(set.species).base_stats;
        let (evs, ivs) = match set.investment {
            pikapro::Investment::StatPoints(sp) => {
                (pikapro::data::Stats(sp.0.map(pikapro::stats::stat_points_to_evs)), pikapro::data::Stats([31; 6]))
            }
            pikapro::Investment::Evs { evs, ivs } => {
                (pikapro::data::Stats(evs.0.map(|ev| u8::try_from(ev).unwrap_or(u8::MAX))), ivs)
            }
        };
        let stat = |kind: Stat| f32::from(calc_stat(kind, base[kind], ivs[kind], evs[kind], set.level, set.nature));
        let max_hp = dex.species(set.species).max_hp.map_or_else(|| stat(Stat::Hp), f32::from);
        Self {
            species: set.species,
            level: set.level,
            types: species_types(dex, set.species),
            tera_type: set.tera_type.unwrap_or(Type::Normal),
            hp: max_hp,
            max_hp,
            stats: [Stat::Atk, Stat::Def, Stat::SpA, Stat::SpD, Stat::Spe].map(stat),
            item: set.item,
            ability: set.ability,
            moves: set.moves,
            ..Self::default()
        }
    }

    fn own(dex: &Dex, mon: &OwnMon) -> Self {
        let mut fighter = Self {
            species: mon.species,
            level: mon.level,
            types: species_types(dex, mon.species),
            tera_type: mon.tera_type,
            hp: f32::from(mon.hp),
            max_hp: f32::from(mon.max_hp.max(1)),
            stats: mon.stats.map(f32::from),
            status: mon.status,
            item: mon.item,
            ability: mon.ability,
            moves: mon.moves,
            ..Self::default()
        };
        if let Some(tera) = mon.terastallized {
            fighter.tera_type = tera;
            fighter.terastallize();
        }
        fighter
    }

    pub fn choice_bound(&self) -> bool {
        self.item.is_some_and(|held| matches!(held, item::CHOICE_BAND | item::CHOICE_SCARF | item::CHOICE_SPECS))
    }

    /// Applies what the log shows of an active Pokémon.
    fn take_the_field(&mut self, active: &ActiveView, strict: bool) {
        self.boosts.copy_from_slice(&active.boosts[..5]);
        self.fresh = active.turns_active == 0;
        self.opening = active.turns_active <= u8::from(strict);
        self.protect_chain = active.counters.protect_chain;
        let has = |mask| active.volatiles.has(mask);
        self.substitute = if has(PublicVolatiles::SUBSTITUTE) { self.max_hp / 4.0 } else { 0.0 };
        self.recharging = has(PublicVolatiles::MUST_RECHARGE);
        self.taunt = if has(PublicVolatiles::TAUNT) { 2 } else { 0 };
        self.seeded = has(PublicVolatiles::LEECH_SEED);
        self.confused = has(PublicVolatiles::CONFUSION);
        self.drowsy = has(PublicVolatiles::YAWN);
        self.locked = active.locked_move.filter(|_| has(PublicVolatiles::LOCKED_MOVE | PublicVolatiles::CHARGING))
            .or(active.choice_move.filter(|_| !strict || self.choice_bound()))
            .or(active.encore_move.filter(|_| has(PublicVolatiles::ENCORE)));
        self.moved = self.locked.is_some() || active.choice_move.is_some();
        if let Some(types) = active.types.filter(|_| !self.terastallized) {
            self.types = [Some(types.primary), types.secondary, None];
        }
        if active.added_type.is_some() {
            self.types[2] = active.added_type;
        }
    }
}

fn mega_species(dex: &Dex, fighter: &Fighter) -> Option<SpeciesId> {
    let item = fighter.item?;
    dex.item(item).mega.iter().find(|&&(base, _)| base == fighter.species).map(|&(_, mega)| mega)
}

fn species_types(dex: &Dex, species: SpeciesId) -> [Option<Type>; 3] {
    let types = dex.species(species).types;
    [Some(types.primary), types.secondary, None]
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Squad {
    pub fighters: StackVec<Fighter, TEAM>,
    /// The fighter in each active slot; a fainted one stays until it is replaced.
    pub active: [Option<u8>; 2],
    pub tera_used: bool,
    pub mega_used: bool,
    pub tailwind: u8,
    pub reflect: u8,
    pub light_screen: u8,
    pub stealth_rock: bool,
    pub spikes: u8,
    pub sticky_web: bool,
    /// This turn's redirecting slot.
    pub redirect: Option<u8>,
    pub wide_guard: bool,
    pub quick_guard: bool,
}

impl Squad {
    pub fn at(&self, slot: usize) -> Option<&Fighter> {
        let fighter = &self.fighters[usize::from(self.active[slot]?)];
        fighter.standing().then_some(fighter)
    }

    pub fn at_mut(&mut self, slot: usize) -> Option<&mut Fighter> {
        let fighter = &mut self.fighters[usize::from(self.active[slot]?)];
        fighter.standing().then_some(fighter)
    }

    /// Standing fighters that are not on the field.
    pub fn bench(&self) -> impl Iterator<Item = u8> + '_ {
        (0..self.fighters.len() as u8)
            .filter(|&index| !self.active.contains(&Some(index)) && self.fighters[usize::from(index)].standing())
    }

    pub fn beaten(&self) -> bool {
        !self.fighters.iter().any(Fighter::standing)
    }

    fn read_conditions(&mut self, side: &PublicSide) {
        let left = |condition, turns: u8| {
            let shown = side.condition(condition);
            if shown.layers == 0 { 0 } else { turns.saturating_sub(shown.turns).max(1) }
        };
        let veil = left(SideCondition::AuroraVeil, CONDITION_TURNS);
        self.tera_used = side.tera_used;
        self.tailwind = left(SideCondition::Tailwind, TAILWIND_TURNS);
        self.reflect = left(SideCondition::Reflect, CONDITION_TURNS).max(veil);
        self.light_screen = left(SideCondition::LightScreen, CONDITION_TURNS).max(veil);
        self.stealth_rock = side.condition(SideCondition::StealthRock).layers > 0;
        self.spikes = side.condition(SideCondition::Spikes).layers;
        self.sticky_web = side.condition(SideCondition::StickyWeb).layers > 0;
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct World {
    /// The planner's side first.
    pub squads: [Squad; 2],
    pub slots: usize,
    pub weather: Option<Weather>,
    pub weather_turns: u8,
    pub terrain: Option<Terrain>,
    pub terrain_turns: u8,
    pub trick_room: u8,
    pub gravity: bool,
    /// Follows rules that older styles get wrong and keep getting wrong, so that they stay the
    /// opponents that were measured. The largest are that only a Choice item binds its holder to one
    /// move, and that Fake Out works on a Pokémon's first turn.
    pub strict: bool,
    /// Champions mechanics: Mega Evolution instead of Terastallization.
    pub champions: bool,
}

/// The sets a format's own team generator gives each species.
#[derive(Debug)]
pub struct Prior {
    sets: Vec<Fighter>,
    by_species: HashMap<SpeciesId, Vec<u32>>,
}

impl Prior {
    /// # Panics
    ///
    /// If the pinned generator cannot build a single team.
    pub fn new(dex: &Dex, format: RandomBattle) -> Self {
        let mut sets = Vec::new();
        let mut by_species: HashMap<SpeciesId, Vec<u32>> = HashMap::new();
        for seed in 0..PRIOR_TEAMS {
            let Ok(team) = random_battle::generate(format, &mut BattleRng::new(Seed::fast(seed))) else { continue };
            for set in &team {
                let index = sets.len() as u32;
                sets.push(Fighter::generated(dex, set));
                by_species.entry(set.species).or_default().push(index);
                let base = dex.species(set.species).base_species;
                if base != set.species {
                    by_species.entry(base).or_default().push(index);
                }
            }
        }
        assert!(!sets.is_empty(), "the team generator builds teams");
        Self { sets, by_species }
    }

    /// A prior from legal Champions sets: teams the pinned generator draws
    /// in `format`'s regulation, in competitive (Sets) mode.
    ///
    /// # Panics
    ///
    /// If the generator cannot build a single team.
    pub fn new_champions(dex: &Dex, format: &pikapro::Format) -> Self {
        let generator = pikapro_teams::TeamGenerator::new(format, pikapro_teams::Mode::Sets)
            .expect("the Champions team generator builds");
        let mut sets = Vec::new();
        let mut by_species: HashMap<SpeciesId, Vec<u32>> = HashMap::new();
        for seed in 0..PRIOR_TEAMS / 8 {
            let Ok(team) = generator.team(seed) else { continue };
            for set in &team.sets {
                let index = sets.len() as u32;
                sets.push(Fighter::from_set(dex, set));
                by_species.entry(set.species).or_default().push(index);
                let base = dex.species(set.species).base_species;
                if base != set.species {
                    by_species.entry(base).or_default().push(index);
                }
            }
        }
        assert!(!sets.is_empty(), "the team generator builds teams");
        Self { sets, by_species }
    }

    fn any(&self, rng: &mut BattleRng) -> Fighter {
        self.sets[rng.random(self.sets.len() as u32) as usize]
    }

    /// A set of `mon`'s species that agrees with as much of what it has shown as any does.
    fn matching(&self, dex: &Dex, mon: &MonView, rng: &mut BattleRng) -> Fighter {
        let species = [mon.details_species, dex.species(mon.details_species).base_species];
        let Some(known) = species.iter().find_map(|id| self.by_species.get(id)) else {
            let mut fighter = self.any(rng);
            fighter.species = mon.species;
            fighter.types = species_types(dex, mon.species);
            return fighter;
        };
        let shown_item = match mon.item {
            ItemState::Known(item) | ItemState::Gone { item: Some(item), .. } => Some(item),
            _ => None,
        };
        let agreement = |set: &Fighter| {
            let moves = mon.moves.iter().filter(|shown| set.moves.contains(&shown.id)).count() * 4;
            let ability = mon.base_ability.known().is_some_and(|ability| ability == set.ability);
            let item = shown_item.is_some() && shown_item == set.item;
            let tera = mon.tera_type == Some(set.tera_type);
            moves + usize::from(ability) + usize::from(item) + usize::from(tera)
        };
        let best = known.iter().map(|&index| agreement(&self.sets[index as usize])).max().unwrap_or(0);
        let start = rng.random(known.len() as u32) as usize;
        let chosen = (0..known.len())
            .map(|step| known[(start + step) % known.len()])
            .find(|&index| agreement(&self.sets[index as usize]) == best)
            .unwrap_or(known[start]);
        self.sets[chosen as usize]
    }

    fn foe(&self, dex: &Dex, mon: &MonView, rng: &mut BattleRng) -> Fighter {
        let mut fighter = self.matching(dex, mon, rng);
        if mon.species != fighter.species && dex.species(mon.species).battle_only {
            fighter.species = mon.species;
            fighter.types = species_types(dex, mon.species);
        }
        for shown in mon.moves.iter().filter(|shown| shown.uses > 0) {
            if !fighter.moves.contains(&shown.id) {
                if fighter.moves.len() == 4 {
                    let spare = fighter.moves.iter().position(|id| mon.revealed(*id).is_none());
                    fighter.moves[spare.unwrap_or(0)] = shown.id;
                } else {
                    fighter.moves.push(shown.id);
                }
            }
        }
        match mon.item {
            ItemState::Known(item) => fighter.item = Some(item),
            ItemState::NoItem | ItemState::Gone { .. } => fighter.item = None,
            ItemState::Unknown => {}
        }
        if let Some(ability) = mon.ability.known() {
            fighter.ability = ability;
        }
        if let Some(tera) = mon.tera_type {
            fighter.tera_type = tera;
            fighter.terastallize();
        }
        fighter.status = mon.status;
        fighter.status_turns = mon.status_turns;
        fighter.hp = if mon.is_fainted() {
            0.0
        } else if mon.hp.is_known() {
            fighter.max_hp * f32::from(mon.hp.hp) / f32::from(mon.hp.max)
        } else {
            fighter.max_hp
        };
        fighter
    }
}

impl World {
    /// One battle `view` allows, with the foe's hidden sets and unseen Pokémon drawn from `prior`.
    pub fn imagine(view: &PlayerView<'_>, prior: &Prior, strict: bool, rng: &mut BattleRng) -> Self {
        let dex = view.public.config.dex;
        let slots = usize::from(view.public.config.active).min(2);
        let field = view.field();
        let mut world = Self {
            slots,
            weather: field.weather,
            weather_turns: CONDITION_TURNS.saturating_sub(field.weather_turns).max(1),
            terrain: field.terrain,
            terrain_turns: CONDITION_TURNS.saturating_sub(field.terrain_turns).max(1),
            trick_room: field.trick_room.map_or(0, |turns| CONDITION_TURNS.saturating_sub(turns).max(1)),
            gravity: field.gravity.is_some(),
            strict,
            champions: view.public.config.mechanics == pikapro::Mechanics::Champions,
            ..Self::default()
        };

        let mine = &mut world.squads[MINE];
        mine.read_conditions(view.my_side());
        for mon in view.own.mons.iter() {
            let mut fighter = Fighter::own(dex, mon);
            if strict && let Some(row) = view.own_row(mon.id) {
                fighter.status_turns = view.my_side().mons[usize::from(row)].status_turns;
            }
            mine.fighters.push(fighter);
        }
        for slot in 0..slots.min(mine.fighters.len()) {
            mine.active[slot] = Some(slot as u8);
            mine.fighters[slot].take_the_field(&view.my_side().slots[slot], strict);
        }

        let side = view.foe_side();
        let foe = &mut world.squads[FOE];
        foe.read_conditions(side);
        for mon in side.mons.iter().take(TEAM) {
            foe.fighters.push(prior.foe(dex, mon, rng));
        }
        while foe.fighters.len() < usize::from(side.team_size).min(TEAM) {
            foe.fighters.push(prior.any(rng));
        }
        for slot in 0..slots {
            let Some(row) = side.slots[slot].row.filter(|&row| usize::from(row) < foe.fighters.len()) else { continue };
            foe.active[slot] = Some(row);
            foe.fighters[usize::from(row)].take_the_field(&side.slots[slot], strict);
        }
        world
    }
}

#[cfg(test)]
mod tests {
    use pikapro::data::gen9::moves as mv;

    use super::*;

    #[test]
    fn only_a_choice_item_binds_a_pokemon_to_the_move_it_used() {
        let mut active = ActiveView::default();
        active.choice_move = Some(mv::PROTECT);
        active.turns_active = 2;
        let locked = |item, strict| {
            let mut fighter = Fighter { item, ..Fighter::default() };
            fighter.take_the_field(&active, strict);
            assert!(fighter.moved);
            fighter.locked
        };
        assert_eq!(locked(Some(item::LEFTOVERS), true), None);
        assert_eq!(locked(Some(item::CHOICE_SCARF), true), Some(mv::PROTECT));
        assert_eq!(locked(Some(item::LEFTOVERS), false), Some(mv::PROTECT));
    }
}
