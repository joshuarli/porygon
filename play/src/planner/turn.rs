//! Plays imagined turns quickly. This is the planner's guess at the rules, never the battle itself.

use pikapro::BattleRng;
use pikapro::data::AbilityId;
use pikapro::data::Dex;
use pikapro::data::MoveCategory;
use pikapro::data::MoveData;
use pikapro::data::MoveFlags;
use pikapro::data::MoveId;
use pikapro::data::MoveTarget;
use pikapro::data::StatBoosts;
use pikapro::data::StatusId;
use pikapro::data::Type;
use pikapro::data::gen9::abilities as ability;
use pikapro::data::gen9::items as item;
use pikapro::data::gen9::moves as mv;
use pikapro::state::Terrain;
use pikapro::state::Weather;
use pikapro::typing;
use pikapro::util::StackVec;
use pikapro_view::StatusKind;

use super::damage;
use super::damage::ATK;
use super::damage::Hit;
use super::damage::Place;
use super::damage::SPA;
use super::damage::SPD;
use super::damage::SPE;
use super::world::Fighter;
use super::world::World;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    Pass,
    Move { id: MoveId, target: Option<Place>, tera: bool, mega: bool },
    /// Brings in the fighter at this index, or revives it when it has fainted.
    Switch(u8),
}

pub type Joint = [Action; 2];

const CONDITION_TURNS: u8 = 5;
const TAILWIND_TURNS: u8 = 4;

#[derive(Clone, Copy, Debug, Default)]
struct Order {
    id: MoveId,
    target: Option<Place>,
}

/// What lasts until the turn ends.
#[derive(Default)]
struct Turn {
    orders: [[Option<Order>; 2]; 2],
    protected: [[bool; 2]; 2],
    flinched: [[bool; 2]; 2],
    helped: [[bool; 2]; 2],
}

fn places(world: &World) -> impl Iterator<Item = Place> + use<> {
    let slots = world.slots;
    (0..2).flat_map(move |side| (0..slots).map(move |slot| Place { side, slot }))
}

pub fn protects(id: MoveId) -> bool {
    matches!(
        id,
        mv::PROTECT | mv::DETECT | mv::SPIKY_SHIELD | mv::KINGS_SHIELD | mv::BANEFUL_BUNKER
            | mv::SILK_TRAP | mv::BURNING_BULWARK | mv::OBSTRUCT
    )
}

/// The places a use of `id` aimed at `target` would reach.
pub fn reached(
    world: &World,
    dex: &Dex,
    from: Place,
    id: MoveId,
    target: Option<Place>,
) -> StackVec<Place, 3> {
    let mut reached = StackVec::new();
    let foe = 1 - from.side;
    let mut add = |place: Place| {
        if world.squads[place.side].at(place.slot).is_some() {
            reached.push(place);
        }
    };
    let ally = Place { side: from.side, slot: 1 - from.slot };
    let spreads = id == mv::EXPANDING_FORCE
        && world.terrain == Some(Terrain::Psychic)
        && world.squads[from.side].at(from.slot).is_some_and(|user| damage::grounded(world, user));
    match dex.move_(id).target {
        MoveTarget::AllAdjacentFoes | MoveTarget::FoeSide => {
            (0..world.slots).for_each(|slot| add(Place { side: foe, slot }));
        }
        MoveTarget::AllAdjacent => {
            (0..world.slots).for_each(|slot| add(Place { side: foe, slot }));
            if world.slots == 2 {
                add(ally);
            }
        }
        _ if spreads => (0..world.slots).for_each(|slot| add(Place { side: foe, slot })),
        MoveTarget::Normal | MoveTarget::AdjacentFoe | MoveTarget::Any | MoveTarget::RandomNormal
        | MoveTarget::Scripted => {
            let wanted = target.unwrap_or(Place { side: foe, slot: 0 });
            if world.squads[wanted.side].at(wanted.slot).is_some() {
                add(wanted);
            } else if wanted.side == foe && world.slots == 2 {
                add(Place { side: foe, slot: 1 - wanted.slot });
            }
        }
        MoveTarget::AdjacentAlly => if world.slots == 2 { add(ally) },
        MoveTarget::AdjacentAllyOrSelf => add(target.unwrap_or(from)),
        MoveTarget::Allies | MoveTarget::AllyTeam => {
            add(from);
            if world.slots == 2 {
                add(ally);
            }
        }
        MoveTarget::User | MoveTarget::AllySide | MoveTarget::All => add(from),
    }
    reached
}

/// Whether the target's side stops a raised-priority move.
pub fn stops_priority(world: &World, from: Place, at: Place) -> bool {
    let squad = &world.squads[at.side];
    from.side != at.side
        && (squad.quick_guard
            || world.terrain == Some(Terrain::Psychic)
                && squad.at(at.slot).is_some_and(|target| damage::grounded(world, target))
            || (0..world.slots).any(|slot| {
                squad.at(slot).is_some_and(|fighter| {
                    matches!(fighter.ability, ability::ARMOR_TAIL | ability::QUEENLY_MAJESTY | ability::DAZZLING)
                })
            }))
}

fn heal(fighter: &mut Fighter, amount: f32) {
    if fighter.standing() {
        fighter.hp = (fighter.hp + amount).min(fighter.max_hp);
    }
}

fn hurt(fighter: &mut Fighter, amount: f32) {
    fighter.hp -= amount;
    if fighter.hp < 1.0 {
        fighter.hp = 0.0;
    } else if fighter.hp * 2.0 <= fighter.max_hp && fighter.item == Some(item::SITRUS_BERRY) {
        fighter.item = None;
        fighter.hp += fighter.max_hp / 4.0;
    }
}

/// Damage that Magic Guard prevents.
fn chip(fighter: &mut Fighter, share: f32) {
    if fighter.standing() && fighter.ability != ability::MAGIC_GUARD {
        hurt(fighter, fighter.max_hp * share);
    }
}

fn keeps_stats(fighter: &Fighter) -> bool {
    fighter.item == Some(item::CLEAR_AMULET)
        || matches!(
            fighter.ability,
            ability::CLEAR_BODY | ability::WHITE_SMOKE | ability::FULL_METAL_BODY | ability::GOOD_AS_GOLD
        )
}

fn change(fighter: &mut Fighter, stages: &[i8], by_foe: bool) {
    let mut lowered = false;
    for (stat, &stage) in stages.iter().take(5).enumerate() {
        let stage = if fighter.ability == ability::CONTRARY { -stage } else { stage };
        if stage < 0 && by_foe && keeps_stats(fighter) {
            continue;
        }
        lowered |= stage < 0;
        fighter.boosts[stat] = (fighter.boosts[stat] + stage).clamp(-6, 6);
    }
    if lowered && by_foe {
        match fighter.ability {
            ability::DEFIANT => fighter.boosts[ATK] = (fighter.boosts[ATK] + 2).min(6),
            ability::COMPETITIVE => fighter.boosts[SPA] = (fighter.boosts[SPA] + 2).min(6),
            _ => {}
        }
    }
    if lowered && fighter.item == Some(item::WHITE_HERB) {
        fighter.item = None;
        fighter.boosts = fighter.boosts.map(|stage| stage.max(0));
    }
}

fn afflict(world: &mut World, at: Place, status: StatusId) {
    let terrain = world.terrain;
    let sunny = damage::sunny(world);
    let Some(target) = world.squads[at.side].at(at.slot) else { return };
    let grounded = damage::grounded(world, target);
    let has = |ty| target.has_type(ty);
    let immune = target.status != StatusKind::None
        || matches!(
            target.ability,
            ability::PURIFYING_SALT | ability::COMATOSE | ability::GOOD_AS_GOLD
        )
        || grounded && terrain == Some(Terrain::Misty)
        || match status {
            StatusId::Burn => {
                has(Type::Fire)
                    || matches!(target.ability, ability::WATER_VEIL | ability::WATER_BUBBLE | ability::THERMAL_EXCHANGE)
            }
            StatusId::Paralysis => has(Type::Electric) || target.ability == ability::LIMBER,
            StatusId::Sleep => {
                grounded && terrain == Some(Terrain::Electric)
                    || matches!(target.ability, ability::INSOMNIA | ability::VITAL_SPIRIT | ability::SWEET_VEIL)
            }
            StatusId::Freeze => has(Type::Ice) || sunny,
            StatusId::Poison | StatusId::Toxic => {
                has(Type::Poison) || has(Type::Steel) || target.ability == ability::IMMUNITY
            }
        };
    let clause = world.strict
        && status == StatusId::Sleep
        && world.squads[at.side].fighters.iter().any(|fighter| fighter.standing() && fighter.status == StatusKind::Sleep);
    if immune || clause {
        return;
    }
    let Some(target) = world.squads[at.side].at_mut(at.slot) else { return };
    if target.item == Some(item::LUM_BERRY) {
        target.item = None;
        return;
    }
    target.status_turns = 0;
    target.status = match status {
        StatusId::Burn => StatusKind::Burn,
        StatusId::Paralysis => StatusKind::Paralysis,
        StatusId::Sleep => StatusKind::Sleep,
        StatusId::Freeze => StatusKind::Freeze,
        StatusId::Poison => StatusKind::Poison,
        StatusId::Toxic => StatusKind::Toxic,
    };
}

fn set_weather(world: &mut World, weather: Weather) {
    if world.weather != Some(weather) {
        world.weather = Some(weather);
        world.weather_turns = CONDITION_TURNS;
    }
}

fn set_terrain(world: &mut World, terrain: Terrain) {
    if world.terrain != Some(terrain) {
        world.terrain = Some(terrain);
        world.terrain_turns = CONDITION_TURNS;
    }
}

/// Brings `index` in at `at`, with what entering the field sets off.
pub fn switch_in(world: &mut World, dex: &Dex, at: Place, index: u8) {
    let squad = &mut world.squads[at.side];
    let incoming = usize::from(index);
    if !squad.fighters[incoming].standing() {
        squad.fighters[incoming].hp = squad.fighters[incoming].max_hp / 2.0;
        squad.fighters[incoming].status = StatusKind::None;
        return;
    }
    if squad.active.contains(&Some(index)) {
        return;
    }
    if let Some(leaving) = squad.active[at.slot] {
        let leaving = &mut squad.fighters[usize::from(leaving)];
        leaving.leave(dex);
        match leaving.ability {
            ability::REGENERATOR => heal(leaving, leaving.max_hp / 3.0),
            ability::NATURAL_CURE => leaving.status = StatusKind::None,
            _ => {}
        }
    }
    squad.active[at.slot] = Some(index);
    let (rocks, spikes, web) = (squad.stealth_rock, squad.spikes, squad.sticky_web);
    let grounded = damage::grounded(world, &world.squads[at.side].fighters[incoming]);
    let entering = &mut world.squads[at.side].fighters[incoming];
    if entering.item != Some(item::HEAVY_DUTY_BOOTS) {
        if rocks {
            let types = entering.types;
            let share = match typing::effectiveness(mv::STEALTH_ROCK, Type::Rock, types, entering.terastallized) {
                pikapro::data::Effectiveness::Immune => 0.0,
                pikapro::data::Effectiveness::Exp(exponent) => 2f32.powi(i32::from(exponent)) / 8.0,
            };
            chip(entering, share);
        }
        if grounded && spikes > 0 {
            chip(entering, [0.125, 0.167, 0.25][usize::from(spikes.min(3)) - 1]);
        }
        if grounded && web {
            change(entering, &[0, 0, 0, 0, -1], true);
        }
    }
    if !entering.standing() {
        return;
    }
    match entering.ability {
        ability::INTIMIDATE => {
            for slot in 0..world.slots {
                if let Some(foe) = world.squads[1 - at.side].at_mut(slot) {
                    match foe.ability {
                        ability::INNER_FOCUS | ability::OWN_TEMPO | ability::OBLIVIOUS | ability::SCRAPPY => {}
                        ability::GUARD_DOG => change(foe, &[1], false),
                        _ if foe.substitute > 0.0 => {}
                        _ => change(foe, &[-1], true),
                    }
                }
            }
        }
        ability::DROUGHT | ability::ORICHALCUM_PULSE => set_weather(world, Weather::Sun),
        ability::DRIZZLE => set_weather(world, Weather::Rain),
        ability::SAND_STREAM => set_weather(world, Weather::Sand),
        ability::SNOW_WARNING => set_weather(world, Weather::Snow),
        ability::DESOLATE_LAND => set_weather(world, Weather::HarshSun),
        ability::PRIMORDIAL_SEA => set_weather(world, Weather::HeavyRain),
        ability::ELECTRIC_SURGE | ability::HADRON_ENGINE => set_terrain(world, Terrain::Electric),
        ability::GRASSY_SURGE => set_terrain(world, Terrain::Grassy),
        ability::MISTY_SURGE => set_terrain(world, Terrain::Misty),
        ability::PSYCHIC_SURGE => set_terrain(world, Terrain::Psychic),
        ability::INTREPID_SWORD => change(entering, &[1], false),
        ability::DAUNTLESS_SHIELD => change(entering, &[0, 1], false),
        ability::HOSPITALITY if world.slots == 2 => {
            if let Some(ally) = world.squads[at.side].at_mut(1 - at.slot) {
                heal(ally, ally.max_hp / 4.0);
            }
        }
        _ => {}
    }
}

fn random_bench(world: &World, side: usize, rng: &mut BattleRng) -> Option<u8> {
    let mut bench = StackVec::<u8, 6>::new();
    for index in world.squads[side].bench() {
        bench.push(index);
    }
    (!bench.is_empty()).then(|| bench[rng.random(bench.len() as u32) as usize])
}

/// Sends random Pokémon in for the fainted.
pub fn replace_fainted(world: &mut World, dex: &Dex, rng: &mut BattleRng) {
    for at in places(world) {
        if world.squads[at.side].at(at.slot).is_none()
            && let Some(index) = random_bench(world, at.side, rng)
        {
            switch_in(world, dex, at, index);
            if world.strict
                && let Some(fighter) = world.squads[at.side].at_mut(at.slot)
            {
                fighter.fresh = false;
            }
        }
    }
}

fn chance(rng: &mut BattleRng, probability: f32) -> bool {
    probability >= 1.0 || probability > 0.0 && (rng.random(1 << 16) as f32) < probability * 65_536.0
}

/// Whether the user can act, after what may stop it.
fn able(world: &mut World, turn: &Turn, from: Place, data: &MoveData, rng: &mut BattleRng) -> bool {
    let strict = world.strict;
    let Some(user) = world.squads[from.side].at_mut(from.slot) else { return false };
    if user.recharging {
        user.recharging = false;
        return false;
    }
    match user.status {
        StatusKind::Sleep => {
            user.status_turns += 1;
            if user.status_turns >= 4 || user.status_turns >= 2 && rng.chance(1, if strict && user.status_turns == 2 { 3 } else { 2 }) {
                user.status = StatusKind::None;
            } else {
                return false;
            }
        }
        StatusKind::Freeze => {
            if data.flags.contains(MoveFlags::DEFROST) || rng.chance(1, 5) {
                user.status = StatusKind::None;
            } else {
                return false;
            }
        }
        StatusKind::Paralysis if rng.chance(1, 4) => return false,
        _ => {}
    }
    if turn.flinched[from.side][from.slot] || user.taunt > 0 && data.category == MoveCategory::Status {
        return false;
    }
    if user.confused {
        if rng.chance(1, 3) {
            user.confused = false;
        } else if rng.chance(1, 3) {
            hurt(user, user.max_hp * 0.08);
            return false;
        }
    }
    true
}

fn redirected(world: &World, dex: &Dex, from: Place, id: MoveId, at: Place) -> Place {
    if world.slots < 2 || at.side == from.side {
        return at;
    }
    let squad = &world.squads[at.side];
    let Some(user) = world.squads[from.side].at(from.slot) else { return at };
    if matches!(user.ability, ability::STALWART | ability::PROPELLER_TAIL) || id == mv::SNIPE_SHOT {
        return at;
    }
    if let Some(slot) = squad.redirect.map(usize::from).filter(|&slot| squad.at(slot).is_some()) {
        return Place { side: at.side, slot };
    }
    let draws = match damage::move_type(dex, world, user, id) {
        Type::Electric => ability::LIGHTNING_ROD,
        Type::Water => ability::STORM_DRAIN,
        _ => return at,
    };
    let other = 1 - at.slot;
    if squad.at(other).is_some_and(|fighter| fighter.ability == draws) {
        Place { side: at.side, slot: other }
    } else {
        at
    }
}

fn absorb(target: &mut Fighter) {
    match target.ability {
        ability::LIGHTNING_ROD | ability::STORM_DRAIN => change(target, &[0, 0, 1], false),
        ability::SAP_SIPPER | ability::WIND_RIDER => change(target, &[1], false),
        ability::MOTOR_DRIVE => change(target, &[0, 0, 0, 0, 1], false),
        ability::WELL_BAKED_BODY => change(target, &[0, 2], false),
        ability::FLASH_FIRE => {}
        _ => heal(target, target.max_hp / 4.0),
    }
}

/// Deals one target's damage and returns what was dealt.
fn strike(
    world: &mut World,
    turn: &mut Turn,
    from: Place,
    at: Place,
    data: &MoveData,
    hit: Hit,
    rng: &mut BattleRng,
) -> f32 {
    let Some(user) = world.squads[from.side].at(from.slot).copied() else { return 0.0 };
    let Some(target) = world.squads[at.side].at_mut(at.slot) else { return 0.0 };
    if hit.absorbed {
        absorb(target);
        return 0.0;
    }
    if hit.damage <= 0.0 {
        return 0.0;
    }
    let mut dealt = hit.damage * (0.919 + 0.0108 * rng.random(16) as f32);
    if rng.chance(1, 24) {
        dealt *= 1.5;
    }
    if turn.helped[from.side][from.slot] {
        dealt *= 1.5;
    }
    let through = data.flags.contains(MoveFlags::BYPASS_SUB) || user.ability == ability::INFILTRATOR;
    if target.substitute > 0.0 && !through {
        target.substitute = (target.substitute - dealt).max(0.0);
        return 0.0;
    }
    let full = target.hp >= target.max_hp;
    if full && target.ability == ability::DISGUISE {
        target.ability = AbilityId::NONE;
        dealt = target.max_hp / 8.0;
    }
    if dealt >= target.hp && full && data.multihit.is_none() {
        if target.item == Some(item::FOCUS_SASH) {
            target.item = None;
            dealt = target.hp - 1.0;
        } else if target.ability == ability::STURDY {
            dealt = target.hp - 1.0;
        }
    }
    dealt = dealt.min(target.hp);
    hurt(target, dealt);
    if target.standing() {
        if target.item == Some(item::AIR_BALLOON) {
            target.item = None;
        }
        if target.ability == ability::STAMINA {
            change(target, &[0, 1], false);
        }
    }
    if world.strict {
        answer(world, at, data, hit);
    }
    let Some(target) = world.squads[at.side].active[at.slot] else { return dealt };
    let target = world.squads[at.side].fighters[usize::from(target)];
    let felled = !target.standing();
    let thorns = data.flags.contains(MoveFlags::CONTACT)
        && user.item != Some(item::PROTECTIVE_PADS)
        && user.ability != ability::LONG_REACH;
    let mut spikes = 0.0;
    if thorns && target.item == Some(item::ROCKY_HELMET) {
        spikes += 1.0 / 6.0;
    }
    if thorns && matches!(target.ability, ability::ROUGH_SKIN | ability::IRON_BARBS) {
        spikes += 1.0 / 8.0;
    }
    let burns = match target.ability {
        ability::FLAME_BODY => Some(StatusId::Burn),
        ability::STATIC => Some(StatusId::Paralysis),
        ability::POISON_POINT => Some(StatusId::Poison),
        _ => None,
    };
    if let Some(status) = burns.filter(|_| thorns)
        && rng.chance(3, 10)
    {
        afflict(world, from, status);
    }
    if let Some(user) = world.squads[from.side].at_mut(from.slot) {
        if spikes > 0.0 {
            chip(user, spikes);
        }
        if felled {
            match user.ability {
                ability::MOXIE | ability::CHILLING_NEIGH => change(user, &[1], false),
                ability::GRIM_NEIGH => change(user, &[0, 0, 1], false),
                _ => {}
            }
        }
    }
    if !felled && user.ability != ability::SHEER_FORCE {
        secondaries(world, turn, from, at, data, rng);
    }
    dealt
}

/// What the damage `hit` did sets off in its target and the Pokémon around it.
fn answer(world: &mut World, at: Place, data: &MoveData, hit: Hit) {
    let squad = &mut world.squads[at.side];
    if let Some(target) = squad.at_mut(at.slot) {
        if target.ability == ability::WEAK_ARMOR && data.category == MoveCategory::Physical {
            change(target, &[0, -1, 0, 0, 2], false);
        }
        if target.item == Some(item::WEAKNESS_POLICY) && hit.super_effective {
            target.item = None;
            change(target, &[2, 0, 2], false);
        }
    } else {
        for place in places(world) {
            if let Some(witness) = world.squads[place.side].at_mut(place.slot)
                && witness.ability == ability::SOUL_HEART
            {
                change(witness, &[0, 0, 1], false);
            }
        }
    }
    let struck = world.squads[at.side].active[at.slot].map(|index| world.squads[at.side].fighters[usize::from(index)]);
    if struck.is_some_and(|target| target.ability == ability::SEED_SOWER) {
        set_terrain(world, Terrain::Grassy);
    }
}

fn secondaries(world: &mut World, turn: &mut Turn, from: Place, at: Place, data: &MoveData, rng: &mut BattleRng) {
    let Some(user) = world.squads[from.side].at(from.slot) else { return };
    let grace = if user.ability == ability::SERENE_GRACE { 2.0 } else { 1.0 };
    let shielded = world.squads[at.side].at(at.slot).is_some_and(|target| {
        target.ability == ability::SHIELD_DUST || target.item == Some(item::COVERT_CLOAK)
    });
    for secondary in data.secondaries {
        if !chance(rng, f32::from(secondary.chance) / 100.0 * grace) {
            continue;
        }
        if let Some(boosts) = secondary.self_boosts
            && let Some(user) = world.squads[from.side].at_mut(from.slot)
        {
            change(user, &boosts.stages, false);
        }
        if shielded {
            continue;
        }
        if let Some(status) = secondary.status {
            afflict(world, at, status);
        }
        let Some(target) = world.squads[at.side].at_mut(at.slot) else { continue };
        if let Some(boosts) = secondary.boosts {
            change(target, &boosts.stages, true);
        }
        match secondary.volatile_status {
            Some("flinch") if target.ability != ability::INNER_FOCUS => {
                turn.flinched[at.side][at.slot] = true;
            }
            Some("confusion") => target.confused = true,
            _ => {}
        }
    }
}

fn boost(world: &mut World, from: Place, at: Place, boosts: &StatBoosts) {
    if let Some(target) = world.squads[at.side].at_mut(at.slot) {
        change(target, &boosts.stages, from.side != at.side);
    }
}

fn act(world: &mut World, dex: &Dex, turn: &mut Turn, from: Place, order: Order, rng: &mut BattleRng) {
    let Order { id, target } = order;
    let data = dex.move_(id);
    if !able(world, turn, from, data, rng) {
        return;
    }
    let strict = world.strict;
    let Some(user) = world.squads[from.side].at_mut(from.slot) else { return };
    let chain = user.protect_chain;
    let opening = user.opening;
    user.protect_chain = 0;
    if user.choice_bound() {
        user.locked = Some(id);
        user.moved = true;
    }
    user.moved |= strict;
    if protects(id) {
        if chance(rng, 3f32.powi(-i32::from(chain.min(6)))) {
            turn.protected[from.side][from.slot] = true;
            user.protect_chain = chain.saturating_add(1);
        }
        return;
    }
    if matches!(id, mv::FAKE_OUT | mv::FIRST_IMPRESSION) && !opening {
        return;
    }
    if strict && matches!(id, mv::METEOR_BEAM | mv::ELECTRO_SHOT) {
        change(user, &[0, 0, 1], false);
    }
    let user = *user;
    let priority = damage::priority(world, from, data, id);
    let mut targets = reached(world, dex, from, id, target);
    let spread = targets.len() > 1 && data.category != MoveCategory::Status;
    let single = matches!(
        data.target,
        MoveTarget::Normal | MoveTarget::AdjacentFoe | MoveTarget::Any | MoveTarget::RandomNormal
    );
    if single && targets.len() == 1 {
        targets[0] = redirected(world, dex, from, id, targets[0]);
    }

    let mut total = 0.0;
    let mut connected = false;
    for index in 0..targets.len() {
        let at = targets[index];
        let hostile = at.side != from.side;
        let Some(aimed) = world.squads[at.side].at(at.slot).copied() else { continue };
        if hostile && data.target != MoveTarget::FoeSide {
            let shielded = turn.protected[at.side][at.slot] && data.flags.contains(MoveFlags::PROTECT)
                || spread && world.squads[at.side].wide_guard
                || priority > 0 && stops_priority(world, from, at);
            let refuses = data.category == MoveCategory::Status
                && (aimed.ability == ability::GOOD_AS_GOLD
                    || aimed.ability == ability::MAGIC_BOUNCE
                    || user.ability == ability::PRANKSTER && aimed.has_type(Type::Dark)
                    || aimed.substitute > 0.0 && !data.flags.contains(MoveFlags::BYPASS_SUB)
                    || data.flags.contains(MoveFlags::POWDER)
                        && (aimed.has_type(Type::Grass)
                            || aimed.ability == ability::OVERCOAT
                            || aimed.item == Some(item::SAFETY_GOGGLES))
                    || id == mv::THUNDER_WAVE && aimed.has_type(Type::Ground));
            if shielded || refuses {
                continue;
            }
            if matches!(id, mv::SUCKER_PUNCH | mv::THUNDERCLAP) {
                let attacking = turn.orders[at.side][at.slot]
                    .is_some_and(|order| dex.move_(order.id).category != MoveCategory::Status);
                if !attacking {
                    continue;
                }
            }
            if !chance(rng, damage::accuracy(world, &user, &aimed, id, data)) {
                continue;
            }
        } else if turn.protected[at.side][at.slot] && data.category != MoveCategory::Status {
            continue;
        }
        connected = true;
        if data.category != MoveCategory::Status {
            let hit = damage::hit(world, dex, from, at, id, spread);
            let dealt = strike(world, turn, from, at, data, hit, rng);
            total += dealt;
            if id == mv::KNOCK_OFF
                && dealt > 0.0
                && let Some(target) = world.squads[at.side].at_mut(at.slot).filter(|target| target.standing())
            {
                target.item = None;
            }
        }
        if let Some(status) = data.status {
            afflict(world, at, status);
        }
        if let Some(boosts) = &data.boosts {
            boost(world, from, at, boosts);
        }
        let Some(aimed) = world.squads[at.side].at_mut(at.slot) else { continue };
        match data.volatile_status {
            Some("taunt") if aimed.ability != ability::OBLIVIOUS => aimed.taunt = 3,
            Some("confusion") => aimed.confused = true,
            Some("leechseed") if !aimed.has_type(Type::Grass) => aimed.seeded = true,
            Some("yawn") if strict => aimed.yawned = aimed.status == StatusKind::None && !aimed.drowsy,
            Some("yawn") => aimed.drowsy = aimed.status == StatusKind::None,
            Some("helpinghand") => turn.helped[at.side][at.slot] = true,
            _ => {}
        }
        if data.category == MoveCategory::Status
            && let Some(share) = data.heal
        {
            heal(aimed, aimed.max_hp * f32::from(share.numerator) / f32::from(share.denominator));
        }
        if data.force_switch
            && let Some(next) = random_bench(world, at.side, rng)
        {
            turn.orders[at.side][at.slot] = None;
            switch_in(world, dex, at, next);
        }
    }

    side_effects(world, from, id, data);
    if strict && total > 0.0 {
        let foes = &mut world.squads[1 - from.side];
        match id {
            mv::STONE_AXE => foes.stealth_rock = true,
            mv::CEASELESS_EDGE => foes.spikes = (foes.spikes + 1).min(3),
            _ => {}
        }
    }
    let Some(user) = world.squads[from.side].at_mut(from.slot) else { return };
    if strict {
        match id {
            mv::WIDE_GUARD | mv::QUICK_GUARD => user.protect_chain = chain.saturating_add(1),
            mv::SCALE_SHOT if total > 0.0 => change(user, &[0, -1, 0, 0, 1], false),
            _ => {}
        }
        let charged = matches!(id, mv::METEOR_BEAM | mv::ELECTRO_SHOT | mv::SOLAR_BEAM | mv::SOLAR_BLADE);
        if charged && user.item == Some(item::POWER_HERB) {
            user.item = None;
        }
        if data.flags.contains(MoveFlags::SOUND) && connected && user.item == Some(item::THROAT_SPRAY) {
            user.item = None;
            change(user, &[0, 0, 1], false);
        }
    }
    if data.self_destruct {
        user.hp = 0.0;
        return;
    }
    if !connected {
        return;
    }
    if let Some(boosts) = &data.self_boosts
        && (!strict || id != mv::DIAMOND_STORM || rng.chance(1, 2))
    {
        change(user, &boosts.stages, false);
    }
    if data.self_volatile == Some("mustrecharge") {
        user.recharging = true;
    }
    if let Some(share) = data.drain {
        heal(user, total * f32::from(share.numerator) / f32::from(share.denominator));
    }
    if let Some(share) = data.recoil.filter(|_| !matches!(user.ability, ability::ROCK_HEAD | ability::MAGIC_GUARD)) {
        hurt(user, total * f32::from(share.numerator) / f32::from(share.denominator));
    }
    if matches!(id, mv::STEEL_BEAM | mv::CHLOROBLAST | mv::MIND_BLOWN) {
        chip(user, 0.5);
    }
    let sheer = user.ability == ability::SHEER_FORCE && !data.secondaries.is_empty();
    if total > 0.0 && user.item == Some(item::LIFE_ORB) && !sheer {
        chip(user, 0.1);
    }
    if data.self_switch.is_some()
        && world.squads[from.side].at(from.slot).is_some()
        && let Some(next) = random_bench(world, from.side, rng)
    {
        switch_in(world, dex, from, next);
    }
}

/// What the move does to its user, a side or the field.
fn side_effects(world: &mut World, from: Place, id: MoveId, data: &MoveData) {
    let sunny = damage::sunny(world);
    let (strict, weather) = (world.strict, world.weather);
    let mine = &mut world.squads[from.side];
    match data.side_condition {
        Some("tailwind") if mine.tailwind == 0 => mine.tailwind = TAILWIND_TURNS,
        Some("reflect") if mine.reflect == 0 => mine.reflect = CONDITION_TURNS,
        Some("lightscreen") if mine.light_screen == 0 => mine.light_screen = CONDITION_TURNS,
        Some("auroraveil") if weather == Some(Weather::Snow) => {
            mine.reflect = mine.reflect.max(CONDITION_TURNS);
            mine.light_screen = mine.light_screen.max(CONDITION_TURNS);
        }
        Some("wideguard") => mine.wide_guard = true,
        Some("quickguard") => mine.quick_guard = true,
        _ => {}
    }
    let foes = &mut world.squads[1 - from.side];
    match data.side_condition {
        Some("stealthrock") => foes.stealth_rock = true,
        Some("spikes") => foes.spikes = (foes.spikes + 1).min(3),
        Some("stickyweb") => foes.sticky_web = true,
        _ => {}
    }
    match data.weather {
        Some("sunnyday") => set_weather(world, Weather::Sun),
        Some("raindance") => set_weather(world, Weather::Rain),
        Some("sandstorm") => set_weather(world, Weather::Sand),
        Some("snowscape") => set_weather(world, Weather::Snow),
        _ => {}
    }
    match data.terrain {
        Some("electricterrain") => set_terrain(world, Terrain::Electric),
        Some("grassyterrain") => set_terrain(world, Terrain::Grassy),
        Some("mistyterrain") => set_terrain(world, Terrain::Misty),
        Some("psychicterrain") => set_terrain(world, Terrain::Psychic),
        _ => {}
    }
    if data.pseudo_weather == Some("trickroom") {
        world.trick_room = if world.trick_room > 0 { 0 } else { CONDITION_TURNS };
    }
    if matches!(data.volatile_status, Some("followme" | "ragepowder")) {
        world.squads[from.side].redirect = Some(from.slot as u8);
    }
    let Some(user) = world.squads[from.side].at_mut(from.slot) else { return };
    match id {
        mv::SYNTHESIS | mv::MOONLIGHT | mv::MORNING_SUN => {
            let share = if sunny { 0.667 } else if weather.is_some() { 0.25 } else { 0.5 };
            heal(user, user.max_hp * share);
        }
        mv::SHORE_UP | mv::WISH | mv::STRENGTH_SAP => heal(user, user.max_hp / 2.0),
        mv::REST if user.hp < user.max_hp => {
            user.hp = user.max_hp;
            user.status = StatusKind::Sleep;
            user.status_turns = 1;
        }
        mv::SUBSTITUTE if user.substitute == 0.0 && user.hp * 4.0 > user.max_hp => {
            user.hp -= user.max_hp / 4.0;
            user.substitute = user.max_hp / 4.0;
        }
        mv::BELLY_DRUM if user.hp * 2.0 > user.max_hp => {
            user.hp -= user.max_hp / 2.0;
            user.boosts[ATK] = 6;
        }
        mv::FILLET_AWAY if user.hp * 2.0 > user.max_hp => {
            user.hp -= user.max_hp / 2.0;
            change(user, &[2, 0, 2, 0, 2], false);
        }
        mv::CLANGOROUS_SOUL if user.hp * 3.0 > user.max_hp => {
            user.hp -= user.max_hp / 3.0;
            if !strict {
                change(user, &[1, 1, 1, 1, 1], false);
            }
        }
        mv::REVIVAL_BLESSING => {
            if let Some(fallen) =
                world.squads[from.side].fighters.iter_mut().find(|fighter| !fighter.standing())
            {
                fallen.hp = fallen.max_hp / 2.0;
                fallen.status = StatusKind::None;
            }
        }
        _ => {}
    }
}

fn end_turn(world: &mut World) {
    let strict = world.strict;
    let sand = world.weather == Some(Weather::Sand);
    let (sunny, rainy) = (damage::sunny(world), damage::rainy(world));
    for at in places(world) {
        let grassy = world.terrain == Some(Terrain::Grassy)
            && world.squads[at.side].at(at.slot).is_some_and(|fighter| damage::grounded(world, fighter));
        let Some(fighter) = world.squads[at.side].at_mut(at.slot) else { continue };
        let sheltered = [Type::Rock, Type::Ground, Type::Steel].into_iter().any(|ty| fighter.has_type(ty))
            || matches!(fighter.ability, ability::SAND_FORCE | ability::SAND_RUSH | ability::SAND_VEIL | ability::OVERCOAT)
            || fighter.item == Some(item::SAFETY_GOGGLES);
        if sand && !sheltered {
            chip(fighter, 1.0 / 16.0);
        }
        if grassy {
            heal(fighter, fighter.max_hp / 16.0);
        }
        match fighter.item {
            Some(item::LEFTOVERS) => heal(fighter, fighter.max_hp / 16.0),
            Some(item::BLACK_SLUDGE) if fighter.has_type(Type::Poison) => heal(fighter, fighter.max_hp / 16.0),
            _ => {}
        }
        match fighter.ability {
            ability::SPEED_BOOST if !fighter.fresh => change(fighter, &[0, 0, 0, 0, 1], false),
            ability::RAIN_DISH if rainy => heal(fighter, fighter.max_hp / 16.0),
            ability::DRY_SKIN if rainy => heal(fighter, fighter.max_hp / 8.0),
            ability::DRY_SKIN | ability::SOLAR_POWER if sunny => chip(fighter, 0.125),
            _ => {}
        }
        match fighter.status {
            StatusKind::Poison | StatusKind::Toxic if fighter.ability == ability::POISON_HEAL => {
                heal(fighter, fighter.max_hp / 8.0);
            }
            StatusKind::Burn => chip(fighter, 1.0 / 16.0),
            StatusKind::Poison => chip(fighter, 0.125),
            StatusKind::Toxic => {
                fighter.status_turns = fighter.status_turns.saturating_add(1).min(15);
                chip(fighter, f32::from(fighter.status_turns) / 16.0);
            }
            _ => {}
        }
        fighter.opening = strict && fighter.fresh;
        fighter.fresh = false;
        fighter.taunt = fighter.taunt.saturating_sub(1);
        let orb = match fighter.item {
            Some(item::FLAME_ORB) => Some(StatusId::Burn),
            Some(item::TOXIC_ORB) => Some(StatusId::Toxic),
            _ => None,
        };
        let seeded = fighter.seeded && fighter.standing();
        let sleeps = std::mem::replace(&mut fighter.drowsy, std::mem::take(&mut fighter.yawned));
        if seeded {
            let share = fighter.max_hp / 8.0;
            chip(fighter, 0.125);
            if let Some(foe) = world.squads[1 - at.side].at_mut(0) {
                heal(foe, share);
            }
        }
        if let Some(status) = orb {
            afflict(world, at, status);
        } else if sleeps {
            afflict(world, at, StatusId::Sleep);
        }
    }
    for squad in &mut world.squads {
        squad.tailwind = squad.tailwind.saturating_sub(1);
        squad.reflect = squad.reflect.saturating_sub(1);
        squad.light_screen = squad.light_screen.saturating_sub(1);
    }
    world.trick_room = world.trick_room.saturating_sub(1);
    world.weather_turns = world.weather_turns.saturating_sub(1);
    if world.weather_turns == 0 {
        world.weather = None;
    }
    world.terrain_turns = world.terrain_turns.saturating_sub(1);
    if world.terrain_turns == 0 {
        world.terrain = None;
    }
}

/// Plays one whole turn, replacements included.
pub fn play(world: &mut World, dex: &Dex, joints: [Joint; 2], rng: &mut BattleRng) {
    let mut turn = Turn::default();
    for squad in &mut world.squads {
        squad.redirect = None;
        squad.wide_guard = false;
        squad.quick_guard = false;
    }
    for at in places(world) {
        match joints[at.side][at.slot] {
            Action::Switch(index) => switch_in(world, dex, at, index),
            Action::Move { id, target, tera, mega } => {
                turn.orders[at.side][at.slot] = Some(Order { id, target });
                let squad = &mut world.squads[at.side];
                if mega && !squad.mega_used {
                    squad.mega_used = true;
                    if let Some(user) = squad.at_mut(at.slot) {
                        user.mega_evolve(dex);
                    }
                }
                if tera && !squad.tera_used {
                    squad.tera_used = true;
                    if let Some(user) = squad.at_mut(at.slot) {
                        user.terastallize();
                    }
                }
            }
            Action::Pass => {}
        }
    }
    let ties = [[rng.random(256), rng.random(256)], [rng.random(256), rng.random(256)]];
    loop {
        let mut first: Option<(Place, Order, (i8, f32, u32))> = None;
        for at in places(world) {
            let Some(order) = turn.orders[at.side][at.slot] else { continue };
            let speed = damage::speed(world, at);
            let rank = (
                damage::priority(world, at, dex.move_(order.id), order.id),
                if world.trick_room > 0 { -speed } else { speed },
                ties[at.side][at.slot],
            );
            if first.as_ref().is_none_or(|(_, _, best)| rank > *best) {
                first = Some((at, order, rank));
            }
        }
        let Some((at, order, _)) = first else { break };
        turn.orders[at.side][at.slot] = None;
        act(world, dex, &mut turn, at, order, rng);
        if world.squads.iter().any(super::world::Squad::beaten) {
            return;
        }
    }
    end_turn(world);
    replace_fainted(world, dex, rng);
}

/// The mean stage change that matters for a fighter's attacks, bulk and speed.
pub fn boost_worth(fighter: &Fighter) -> f32 {
    let physical = fighter.stats[ATK] > fighter.stats[SPA];
    let attack = fighter.boosts[if physical { ATK } else { SPA }];
    let bulk = fighter.boosts[damage::DEF] + fighter.boosts[SPD];
    f32::from(attack) + 0.4 * f32::from(bulk) + 0.6 * f32::from(fighter.boosts[SPE])
}
