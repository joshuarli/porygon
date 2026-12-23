//! Damage and speed estimates over a [`World`]. They cover the items, abilities and field effects
//! that random battles deal out often; the engine alone decides what really happens.

use pikapro::data::AbilityId;
use pikapro::data::Dex;
use pikapro::data::Effectiveness;
use pikapro::data::ItemId;
use pikapro::data::MoveCategory;
use pikapro::data::MoveData;
use pikapro::data::MoveFlags;
use pikapro::data::MoveId;
use pikapro::data::Type;
use pikapro::data::gen9::abilities as ability;
use pikapro::data::gen9::items as item;
use pikapro::data::gen9::moves as mv;
use pikapro::state::Terrain;
use pikapro::state::Weather;
use pikapro::typing;
use pikapro::typing::AbilityFact;
use pikapro::typing::MoveUser;
use pikapro_view::StatusKind;

use super::world::Fighter;
use super::world::World;

pub const ATK: usize = 0;
pub const DEF: usize = 1;
pub const SPA: usize = 2;
pub const SPD: usize = 3;
pub const SPE: usize = 4;

/// A side and a slot of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub side: usize,
    pub slot: usize,
}

/// The mean damage of a use that hits, and what the target's ability does instead of taking it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hit {
    pub damage: f32,
    pub absorbed: bool,
    pub super_effective: bool,
}

const ABSORBED: Hit = Hit { damage: 0.0, absorbed: true, super_effective: false };
const NOTHING: Hit = Hit { damage: 0.0, absorbed: false, super_effective: false };

const TYPE_ITEMS: [(ItemId, Type); 18] = [
    (item::SILK_SCARF, Type::Normal),
    (item::CHARCOAL, Type::Fire),
    (item::MYSTIC_WATER, Type::Water),
    (item::MIRACLE_SEED, Type::Grass),
    (item::MAGNET, Type::Electric),
    (item::NEVER_MELT_ICE, Type::Ice),
    (item::BLACK_BELT, Type::Fighting),
    (item::POISON_BARB, Type::Poison),
    (item::SOFT_SAND, Type::Ground),
    (item::SHARP_BEAK, Type::Flying),
    (item::TWISTED_SPOON, Type::Psychic),
    (item::SILVER_POWDER, Type::Bug),
    (item::HARD_STONE, Type::Rock),
    (item::SPELL_TAG, Type::Ghost),
    (item::DRAGON_FANG, Type::Dragon),
    (item::BLACK_GLASSES, Type::Dark),
    (item::METAL_COAT, Type::Steel),
    (item::FAIRY_FEATHER, Type::Fairy),
];

fn staged(value: f32, stage: i8) -> f32 {
    let stage = f32::from(stage);
    if stage >= 0.0 { value * (2.0 + stage) / 2.0 } else { value * 2.0 / (2.0 - stage) }
}

pub fn sunny(world: &World) -> bool {
    matches!(world.weather, Some(Weather::Sun | Weather::HarshSun))
}

pub fn rainy(world: &World) -> bool {
    matches!(world.weather, Some(Weather::Rain | Weather::HeavyRain))
}

pub fn grounded(world: &World, fighter: &Fighter) -> bool {
    world.gravity
        || !(fighter.has_type(Type::Flying)
            || fighter.ability == ability::LEVITATE
            || fighter.item == Some(item::AIR_BALLOON))
}

/// The stat Protosynthesis or Quark Drive raises now.
fn paradox_stat(world: &World, fighter: &Fighter) -> Option<usize> {
    let active = match fighter.ability {
        ability::PROTOSYNTHESIS => sunny(world) || fighter.item == Some(item::BOOSTER_ENERGY),
        ability::QUARK_DRIVE => {
            world.terrain == Some(Terrain::Electric) || fighter.item == Some(item::BOOSTER_ENERGY)
        }
        _ => false,
    };
    active.then(|| {
        (0..5).fold(0, |best, stat| {
            let value = |stat: usize| staged(fighter.stats[stat], fighter.boosts[stat]);
            if value(stat) > value(best) { stat } else { best }
        })
    })
}

pub fn speed(world: &World, place: Place) -> f32 {
    let squad = &world.squads[place.side];
    let Some(fighter) = squad.at(place.slot) else { return 0.0 };
    let mut speed = staged(fighter.stats[SPE], fighter.boosts[SPE]);
    let doubled = match fighter.ability {
        ability::CHLOROPHYLL => sunny(world),
        ability::SWIFT_SWIM => rainy(world),
        ability::SAND_RUSH => world.weather == Some(Weather::Sand),
        ability::SLUSH_RUSH => world.weather == Some(Weather::Snow),
        ability::SURGE_SURFER => world.terrain == Some(Terrain::Electric),
        _ => false,
    };
    if doubled {
        speed *= 2.0;
    }
    if paradox_stat(world, fighter) == Some(SPE) || fighter.item == Some(item::CHOICE_SCARF) {
        speed *= 1.5;
    }
    if fighter.item == Some(item::IRON_BALL) {
        speed *= 0.5;
    }
    if fighter.ability == ability::QUICK_FEET && fighter.status != StatusKind::None {
        speed *= 1.5;
    } else if fighter.status == StatusKind::Paralysis {
        speed *= 0.5;
    }
    if squad.tailwind > 0 {
        speed *= 2.0;
    }
    speed
}

pub fn priority(world: &World, place: Place, data: &MoveData, id: MoveId) -> i8 {
    let Some(user) = world.squads[place.side].at(place.slot) else { return 0 };
    let raised = match user.ability {
        ability::PRANKSTER if data.category == MoveCategory::Status => 1,
        ability::GALE_WINGS if data.ty == Type::Flying && user.hp >= user.max_hp => 1,
        ability::TRIAGE if data.flags.contains(MoveFlags::HEAL) => 3,
        _ if id == mv::GRASSY_GLIDE && world.terrain == Some(Terrain::Grassy) && grounded(world, user) => 1,
        _ => 0,
    };
    data.priority + raised
}

pub fn move_type(dex: &Dex, world: &World, user: &Fighter, id: MoveId) -> Type {
    let mut facts = MoveUser::new(dex, user.species);
    facts.types = user.types;
    facts.tera = user.terastallized.then_some(user.tera_type);
    facts.item = Some(user.item);
    facts.ability = AbilityFact::Known(Some(user.ability));
    facts.grounded = Some(grounded(world, user));
    facts.weather = Some(world.weather);
    facts.terrain = world.terrain;
    typing::move_type(dex, id, &facts).unwrap_or(dex.move_(id).ty)
}

fn power(world: &World, dex: &Dex, id: MoveId, user: &Fighter, target: &Fighter, data: &MoveData) -> f32 {
    let base = f32::from(data.base_power);
    let doubled = |condition: bool| if condition { base * 2.0 } else { base };
    let weight = |fighter: &Fighter| f32::from(dex.species(fighter.species).weight_hg) / 10.0;
    let raised = |fighter: &Fighter| fighter.boosts.iter().map(|&stage| f32::from(stage.max(0))).sum::<f32>();
    match id {
        mv::ACROBATICS => doubled(user.item.is_none()),
        mv::ERUPTION | mv::WATER_SPOUT | mv::DRAGON_ENERGY => base * user.hp / user.max_hp,
        mv::FLAIL | mv::REVERSAL => match user.hp / user.max_hp {
            left if left < 0.1 => 150.0,
            left if left < 0.35 => 90.0,
            _ => 30.0,
        },
        mv::FACADE => doubled(user.status != StatusKind::None),
        mv::HEX | mv::INFERNAL_PARADE => doubled(target.status != StatusKind::None),
        mv::VENOSHOCK | mv::BARB_BARRAGE => {
            doubled(matches!(target.status, StatusKind::Poison | StatusKind::Toxic))
        }
        mv::POLTERGEIST if world.strict && target.item.is_none() => 0.0,
        mv::KNOCK_OFF => if target.item.is_some() { base * 1.5 } else { base },
        mv::STORED_POWER | mv::POWER_TRIP => 20.0 + 20.0 * raised(user),
        mv::LOW_KICK | mv::GRASS_KNOT => match weight(target) {
            kg if kg >= 200.0 => 120.0,
            kg if kg >= 100.0 => 100.0,
            kg if kg >= 50.0 => 80.0,
            kg if kg >= 25.0 => 60.0,
            _ => 40.0,
        },
        mv::HEAVY_SLAM | mv::HEAT_CRASH => match weight(user) / weight(target).max(0.1) {
            ratio if ratio >= 5.0 => 120.0,
            ratio if ratio >= 4.0 => 100.0,
            ratio if ratio >= 3.0 => 80.0,
            ratio if ratio >= 2.0 => 60.0,
            _ => 40.0,
        },
        mv::GYRO_BALL => (25.0 * target.stats[SPE] / user.stats[SPE].max(1.0) + 1.0).min(150.0),
        mv::ELECTRO_BALL => (40.0 * user.stats[SPE] / target.stats[SPE].max(1.0)).clamp(40.0, 150.0),
        mv::HARD_PRESS => 100.0 * target.hp / target.max_hp,
        mv::WEATHER_BALL => doubled(world.weather.is_some()),
        mv::TERRAIN_PULSE => doubled(world.terrain.is_some() && grounded(world, user)),
        mv::RISING_VOLTAGE => doubled(world.terrain == Some(Terrain::Electric) && grounded(world, target)),
        mv::EXPANDING_FORCE if world.terrain == Some(Terrain::Psychic) && grounded(world, user) => base * 1.5,
        mv::SOLAR_BEAM | mv::SOLAR_BLADE if !sunny(world) && user.item != Some(item::POWER_HERB) => base * 0.5,
        mv::METEOR_BEAM if user.item != Some(item::POWER_HERB) => base * 0.5,
        mv::ELECTRO_SHOT if !rainy(world) && user.item != Some(item::POWER_HERB) => base * 0.5,
        mv::FUTURE_SIGHT | mv::DOOM_DESIRE => base * 0.5,
        mv::FOCUS_PUNCH => base * 0.4,
        mv::TRIPLE_AXEL => base * 5.0,
        mv::POPULATION_BOMB => base * 7.0,
        _ => match data.multihit {
            Some(_) if user.ability == ability::SKILL_LINK => base * 5.0,
            Some((low, high)) if low != high => {
                base * if user.item == Some(item::LOADED_DICE) { 4.5 } else { 3.1 }
            }
            Some((hits, _)) => base * f32::from(hits),
            None => base,
        },
    }
}

fn fixed_damage(id: MoveId, user: &Fighter, target: &Fighter) -> Option<f32> {
    match id {
        mv::SEISMIC_TOSS | mv::NIGHT_SHADE => Some(f32::from(user.level)),
        mv::SUPER_FANG | mv::NATURES_MADNESS | mv::RUINATION => Some(target.hp / 2.0),
        mv::FINAL_GAMBIT => Some(user.hp),
        mv::ENDEAVOR => Some((target.hp - user.hp).max(0.0)),
        _ => None,
    }
}

fn absorbs(holder: AbilityId, ty: Type, data: &MoveData) -> bool {
    match holder {
        ability::EARTH_EATER => ty == Type::Ground,
        ability::VOLT_ABSORB | ability::LIGHTNING_ROD | ability::MOTOR_DRIVE => ty == Type::Electric,
        ability::WATER_ABSORB | ability::STORM_DRAIN | ability::DRY_SKIN => ty == Type::Water,
        ability::FLASH_FIRE | ability::WELL_BAKED_BODY => ty == Type::Fire,
        ability::SAP_SIPPER => ty == Type::Grass,
        ability::WIND_RIDER => data.flags.contains(MoveFlags::WIND),
        _ => false,
    }
}

fn attacker_ability(world: &World, user: &Fighter, ty: Type, data: &MoveData, power: f32, physical: bool) -> f32 {
    let flagged = |flag| data.flags.contains(flag);
    let pinch = |of: Type| if ty == of && user.hp * 3.0 <= user.max_hp { 1.5 } else { 1.0 };
    let when = |condition: bool, factor: f32| if condition { factor } else { 1.0 };
    match user.ability {
        ability::HUGE_POWER | ability::PURE_POWER => when(physical, 2.0),
        ability::HUSTLE | ability::GORILLA_TACTICS => when(physical, 1.5),
        ability::GUTS => when(physical && user.status != StatusKind::None, 1.5),
        ability::TECHNICIAN => when(power <= 60.0, 1.5),
        ability::SHEER_FORCE => when(!data.secondaries.is_empty(), 1.3),
        ability::TOUGH_CLAWS => when(flagged(MoveFlags::CONTACT), 1.3),
        ability::IRON_FIST => when(flagged(MoveFlags::PUNCH), 1.2),
        ability::STRONG_JAW => when(flagged(MoveFlags::BITE), 1.5),
        ability::MEGA_LAUNCHER => when(flagged(MoveFlags::PULSE), 1.5),
        ability::SHARPNESS => when(flagged(MoveFlags::SLICING), 1.5),
        ability::PUNK_ROCK => when(flagged(MoveFlags::SOUND), 1.3),
        ability::RECKLESS => when(data.recoil.is_some(), 1.2),
        ability::AERILATE | ability::PIXILATE | ability::REFRIGERATE | ability::GALVANIZE => {
            when(data.ty == Type::Normal && ty != Type::Normal, 1.2)
        }
        ability::TRANSISTOR => when(ty == Type::Electric, 1.3),
        ability::DRAGONS_MAW => when(ty == Type::Dragon, 1.5),
        ability::ROCKY_PAYLOAD => when(ty == Type::Rock, 1.5),
        ability::STEELWORKER | ability::STEELY_SPIRIT => when(ty == Type::Steel, 1.5),
        ability::WATER_BUBBLE => when(ty == Type::Water, 2.0),
        ability::BLAZE => pinch(Type::Fire),
        ability::TORRENT => pinch(Type::Water),
        ability::OVERGROW => pinch(Type::Grass),
        ability::SWARM => pinch(Type::Bug),
        ability::SOLAR_POWER => when(!physical && sunny(world), 1.5),
        ability::ORICHALCUM_PULSE => when(physical && sunny(world), 1.33),
        ability::HADRON_ENGINE => when(!physical && world.terrain == Some(Terrain::Electric), 1.33),
        ability::SAND_FORCE => when(
            world.weather == Some(Weather::Sand) && matches!(ty, Type::Rock | Type::Ground | Type::Steel),
            1.3,
        ),
        _ => 1.0,
    }
}

fn attacker_item(user: &Fighter, ty: Type, physical: bool, effectiveness: f32) -> f32 {
    let Some(held) = user.item else { return 1.0 };
    match held {
        item::LIFE_ORB => 1.3,
        item::CHOICE_BAND if physical => 1.5,
        item::CHOICE_SPECS if !physical => 1.5,
        item::EXPERT_BELT if effectiveness > 1.0 => 1.2,
        item::LIGHT_BALL => 2.0,
        item::WELLSPRING_MASK | item::HEARTHFLAME_MASK | item::CORNERSTONE_MASK => 1.2,
        _ if TYPE_ITEMS.contains(&(held, ty)) => 1.2,
        _ => 1.0,
    }
}

fn defender(world: &World, target: &Fighter, ty: Type, data: &MoveData, physical: bool, effectiveness: f32) -> f32 {
    let contact = data.flags.contains(MoveFlags::CONTACT);
    let when = |condition: bool, factor: f32| if condition { factor } else { 1.0 };
    let from_ability = match target.ability {
        ability::MULTISCALE | ability::SHADOW_SHIELD => when(target.hp >= target.max_hp, 0.5),
        ability::FILTER | ability::SOLID_ROCK | ability::PRISM_ARMOR => when(effectiveness > 1.0, 0.75),
        ability::THICK_FAT => when(matches!(ty, Type::Fire | Type::Ice), 0.5),
        ability::HEATPROOF | ability::WATER_BUBBLE => when(ty == Type::Fire, 0.5),
        ability::PURIFYING_SALT => when(ty == Type::Ghost, 0.5),
        ability::ICE_SCALES => when(!physical, 0.5),
        ability::FUR_COAT => when(physical, 0.5),
        ability::FLUFFY => when(contact, 0.5) * when(ty == Type::Fire, 2.0),
        ability::DRY_SKIN => when(ty == Type::Fire, 1.25),
        ability::PUNK_ROCK => when(data.flags.contains(MoveFlags::SOUND), 0.5),
        ability::MARVEL_SCALE => when(physical && target.status != StatusKind::None, 0.67),
        ability::GRASS_PELT => when(physical && world.terrain == Some(Terrain::Grassy), 0.67),
        _ => 1.0,
    };
    let from_item = match target.item {
        Some(item::ASSAULT_VEST) => when(!physical, 0.67),
        Some(item::EVIOLITE) => 0.67,
        _ => 1.0,
    };
    from_ability * from_item
}

fn field(world: &World, dex: &Dex, id: MoveId, ty: Type, user: &Fighter, target: &Fighter) -> f32 {
    let mut factor = 1.0;
    match ty {
        Type::Fire if sunny(world) => factor *= 1.5,
        Type::Water if rainy(world) => factor *= 1.5,
        Type::Water if world.weather == Some(Weather::HarshSun) => return 0.0,
        Type::Fire if world.weather == Some(Weather::HeavyRain) => return 0.0,
        Type::Water if sunny(world) && id != mv::HYDRO_STEAM => factor *= 0.5,
        Type::Water if sunny(world) => factor *= 1.5,
        Type::Fire if rainy(world) => factor *= 0.5,
        _ => {}
    }
    match world.terrain {
        Some(Terrain::Electric) if ty == Type::Electric && grounded(world, user) => factor *= 1.3,
        Some(Terrain::Grassy) if ty == Type::Grass && grounded(world, user) => factor *= 1.3,
        Some(Terrain::Psychic) if ty == Type::Psychic && grounded(world, user) => factor *= 1.3,
        Some(Terrain::Misty) if ty == Type::Dragon && grounded(world, target) => factor *= 0.5,
        _ => {}
    }
    if world.terrain == Some(Terrain::Grassy) && grounded(world, target)
        && matches!(id, mv::EARTHQUAKE | mv::BULLDOZE)
    {
        factor *= 0.5;
    }
    let ruined = |of: AbilityId, holder: &Fighter| {
        holder.ability != of && world.squads.iter().any(|squad| {
            (0..world.slots).any(|slot| squad.at(slot).is_some_and(|fighter| fighter.ability == of))
        })
    };
    if dex.move_(id).category == MoveCategory::Physical {
        if ruined(ability::SWORD_OF_RUIN, target) {
            factor /= 0.75;
        }
        if ruined(ability::TABLETS_OF_RUIN, user) {
            factor *= 0.75;
        }
    } else {
        if ruined(ability::BEADS_OF_RUIN, target) {
            factor /= 0.75;
        }
        if ruined(ability::VESSEL_OF_RUIN, user) {
            factor *= 0.75;
        }
    }
    factor
}

/// What `id` does to `at` when it connects. `spread` is whether it has more than one target.
pub fn hit(world: &World, dex: &Dex, from: Place, at: Place, id: MoveId, spread: bool) -> Hit {
    let squad = &world.squads[at.side];
    let (Some(user), Some(target)) = (world.squads[from.side].at(from.slot), squad.at(at.slot)) else {
        return NOTHING;
    };
    let data = dex.move_(id);
    if data.category == MoveCategory::Status {
        return NOTHING;
    }
    let ty = move_type(dex, world, user, id);
    let ignores = matches!(user.ability, ability::MOLD_BREAKER | ability::TERAVOLT | ability::TURBOBLAZE);
    if !ignores {
        let blocked = match target.ability {
            ability::LEVITATE => ty == Type::Ground && !world.gravity,
            ability::BULLETPROOF => data.flags.contains(MoveFlags::BULLET),
            ability::SOUNDPROOF => data.flags.contains(MoveFlags::SOUND),
            ability::TELEPATHY => from.side == at.side,
            _ => false,
        };
        if blocked {
            return NOTHING;
        }
        if absorbs(target.ability, ty, data) {
            return ABSORBED;
        }
    }
    if ty == Type::Ground && target.item == Some(item::AIR_BALLOON) {
        return NOTHING;
    }
    let pierces = matches!(user.ability, ability::SCRAPPY | ability::MINDS_EYE)
        && matches!(ty, Type::Normal | Type::Fighting);
    let types = if pierces {
        target.types.map(|of| of.filter(|&of| of != Type::Ghost))
    } else {
        target.types
    };
    let effectiveness = match typing::effectiveness(id, ty, types, target.terastallized) {
        Effectiveness::Immune => return NOTHING,
        Effectiveness::Exp(exponent) => 2f32.powi(i32::from(exponent)),
    };
    if target.ability == ability::WONDER_GUARD && effectiveness <= 1.0 && !ignores {
        return NOTHING;
    }
    if let Some(damage) = fixed_damage(id, user, target) {
        return Hit { damage, ..NOTHING };
    }

    let mut power = power(world, dex, id, user, target, data);
    if power == 0.0 {
        return NOTHING;
    }
    if user.terastallized && ty == user.tera_type && power < 60.0 && data.multihit.is_none() {
        power = 60.0;
    }
    let stat = |fighter: &Fighter, stat: usize| {
        let boosted = staged(fighter.stats[stat], fighter.boosts[stat]);
        if paradox_stat(world, fighter) == Some(stat) { boosted * 1.3 } else { boosted }
    };
    let adapts = matches!(id, mv::TERA_BLAST | mv::TERA_STARSTORM) && user.terastallized || id == mv::PHOTON_GEYSER;
    let physical = if adapts { stat(user, ATK) > stat(user, SPA) } else { data.category == MoveCategory::Physical };
    let attack = match id {
        mv::BODY_PRESS => stat(user, DEF),
        mv::FOUL_PLAY => stat(target, ATK),
        _ if target.ability == ability::UNAWARE && !ignores => user.stats[if physical { ATK } else { SPA }],
        _ => stat(user, if physical { ATK } else { SPA }),
    };
    let on_defense = physical || matches!(id, mv::PSYSHOCK | mv::PSYSTRIKE | mv::SECRET_SWORD);
    let mut defense = if user.ability == ability::UNAWARE {
        target.stats[if on_defense { DEF } else { SPD }]
    } else {
        stat(target, if on_defense { DEF } else { SPD })
    };
    if on_defense && world.weather == Some(Weather::Snow) && target.has_type(Type::Ice)
        || !on_defense && world.weather == Some(Weather::Sand) && target.has_type(Type::Rock)
    {
        defense *= 1.5;
    }

    let own_type = dex.species(user.species).types.contains(ty);
    let tera_type = user.terastallized && user.tera_type == ty;
    let stab = match (own_type || user.has_type(ty), tera_type) {
        (true, true) if own_type => if user.ability == ability::ADAPTABILITY { 2.25 } else { 2.0 },
        (false, false) => 1.0,
        _ if user.ability == ability::ADAPTABILITY => 2.0,
        _ => 1.5,
    };
    let always_critical = matches!(id, mv::SURGING_STRIKES | mv::WICKED_BLOW | mv::FLOWER_TRICK | mv::FROST_BREATH);
    let screened = if physical { squad.reflect } else { squad.light_screen } > 0
        && from.side != at.side
        && !always_critical
        && user.ability != ability::INFILTRATOR;
    let base = (2.0 * f32::from(user.level) / 5.0 + 2.0) * power * attack / defense.max(1.0) / 50.0 + 2.0;
    let partner = |place: Place| world.squads[place.side].at(1 - place.slot).map(|fighter| fighter.ability);
    let mut damage = base * 0.925 * stab * effectiveness
        * attacker_ability(world, user, ty, data, power, physical)
        * attacker_item(user, ty, physical, effectiveness)
        * field(world, dex, id, ty, user, target);
    if !ignores {
        damage *= defender(world, target, ty, data, physical, effectiveness);
    }
    if spread {
        damage *= 0.75;
    }
    if always_critical {
        damage *= 1.5;
    }
    if physical && user.status == StatusKind::Burn && user.ability != ability::GUTS && id != mv::FACADE {
        damage *= 0.5;
    }
    if screened {
        damage *= if world.slots == 2 { 0.67 } else { 0.5 };
    }
    if user.ability == ability::TINTED_LENS && effectiveness < 1.0 {
        damage *= 2.0;
    }
    if world.slots == 2 && partner(at) == Some(ability::FRIEND_GUARD) {
        damage *= 0.75;
    }
    if world.slots == 2 && partner(from) == Some(ability::POWER_SPOT) {
        damage *= 1.3;
    }
    if user.ability == ability::SUPREME_OVERLORD {
        let fallen = world.squads[from.side].fighters.iter().filter(|fighter| !fighter.standing()).count();
        damage *= 1.0 + 0.1 * fallen as f32;
    }
    if matches!(id, mv::LAST_RESPECTS) {
        let fallen = world.squads[from.side].fighters.iter().filter(|fighter| !fighter.standing()).count();
        damage *= 1.0 + fallen as f32;
    }
    Hit { damage, absorbed: false, super_effective: effectiveness > 1.0 }
}

/// The chance that `id` connects, before any protection.
pub fn accuracy(world: &World, user: &Fighter, target: &Fighter, id: MoveId, data: &MoveData) -> f32 {
    let base = match id {
        mv::THUNDER | mv::HURRICANE | mv::BLEAKWIND_STORM | mv::WILDBOLT_STORM | mv::SANDSEAR_STORM
            if rainy(world) => return 1.0,
        mv::BLIZZARD if world.weather == Some(Weather::Snow) => return 1.0,
        mv::TOXIC if user.has_type(Type::Poison) => return 1.0,
        _ => match data.accuracy {
            None => return 1.0,
            Some(percent) => f32::from(percent) / 100.0,
        },
    };
    if user.ability == ability::NO_GUARD || target.ability == ability::NO_GUARD {
        return 1.0;
    }
    let factor = match (user.ability, user.item) {
        (ability::COMPOUND_EYES, _) => 1.3,
        (ability::HUSTLE, _) if data.category == MoveCategory::Physical => 0.8,
        (_, Some(item::WIDE_LENS)) => 1.1,
        _ => 1.0,
    };
    (base * factor).min(1.0)
}
