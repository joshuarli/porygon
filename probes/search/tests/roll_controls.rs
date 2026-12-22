use poke_engine::{
    choices::{Choice, Choices, MOVES},
    engine::{abilities::Abilities, generate_instructions::calculate_both_damage_rolls,
        items::Items, state::Terrain},
    state::{PokemonType::*, State},
};

fn maxima(state: &State, attack: Choice) -> [i16; 2] {
    calculate_both_damage_rolls(state, attack, MOVES[&Choices::SPLASH].clone(), true)
        .0.unwrap().try_into().unwrap()
}

#[track_caller]
fn check(before: i16, after: i16, observed: f64) {
    println!("reverse maximum {before} -> {after} for observed {observed}");
    let plausible = |value: i16| {
        let max = f64::from(value);
        (max * 0.85 * 0.975 - 5.0..=max * 1.025 + 5.0).contains(&observed)
    };
    assert!(!plausible(before) && plausible(after), "{before} -> {after} for {observed}");
}

#[test]
fn scrappy_skips_ghost_only_outside_tera() {
    let mut state = State::default();
    let actor = state.side_one.get_active();
    actor.attack = 361;
    actor.types = (FLYING, FIGHTING);
    actor.ability = Abilities::SCRAPPY;
    actor.item = Items::LIFEORB;
    let target = state.side_two.get_active();
    target.types = (ROCK, DARK);
    target.terastallized = true;
    target.tera_type = GHOST;
    target.defense = 316;
    let rolls = |s: &State| maxima(s, MOVES[&Choices::CLOSECOMBAT].clone())[0];
    let before = rolls(&state);
    assert_eq!(before, 0);
    let target = state.side_two.get_active();
    target.terastallized = false;
    target.types = (GHOST, TYPELESS);
    check(before, rolls(&state), 224.018);
    state.side_one.get_active().ability = Abilities::NONE;
    assert_eq!(rolls(&state), 0);
}

#[test]
fn itemless_acrobatics_doubles_after_the_tera_floor() {
    let mut state = State::default();
    let actor = state.side_one.get_active();
    actor.attack = 311;
    actor.types = (FIGHTING, FLYING);
    actor.ability = Abilities::UNBURDEN;
    actor.terastallized = true;
    actor.tera_type = FLYING;
    let target = state.side_two.get_active();
    target.types = (DRAGON, PSYCHIC);
    target.defense = 217;
    let mut attack = MOVES[&Choices::ACROBATICS].clone();
    let before = maxima(&state, attack.clone())[0];
    assert_eq!(before, 292);
    // The pinned Showdown move doubles its base power before the Tera check.
    attack.base_power *= 2.0;
    attack.move_id = Choices::NONE;
    check(before, maxima(&state, attack)[0], 234.0156);
}

#[test]
fn grassy_glide_floor_precedes_the_terrain_modifier() {
    let mut state = State::default();
    state.terrain.terrain_type = Terrain::GRASSYTERRAIN;
    state.terrain.turns_remaining = 3;
    let actor = state.side_one.get_active();
    actor.attack = 349;
    actor.types = (GRASS, TYPELESS);
    actor.ability = Abilities::GRASSYSURGE;
    actor.item = Items::LIFEORB;
    actor.terastallized = true;
    actor.tera_type = GRASS;
    let target = state.side_two.get_active();
    target.types = (DARK, TYPELESS);
    target.ability = Abilities::FURCOAT;
    target.defense = 157;
    let mut attack = MOVES[&Choices::GRASSYGLIDE].clone();
    let before = maxima(&state, attack.clone())[1];
    assert_eq!(before, 288);
    attack.priority = 1;
    check(before, maxima(&state, attack)[1], 225.9844);
}

#[test]
fn sniper_does_not_change_the_reverse_critical_roll() {
    let mut state = State::default();
    state.side_one.attack_boost = 1;
    let actor = state.side_one.get_active();
    actor.attack = 289;
    actor.types = (WATER, DRAGON);
    actor.ability = Abilities::SNIPER;
    actor.item = Items::LUMBERRY;
    actor.terastallized = true;
    actor.tera_type = STEEL;
    let target = state.side_two.get_active();
    target.types = (PSYCHIC, TYPELESS);
    target.defense = 257;
    target.terastallized = true;
    target.tera_type = STEEL;
    let outrage = MOVES[&Choices::OUTRAGE].clone();
    let before = maxima(&state, outrage.clone());
    assert_eq!(before, [128, 192]);
    state.side_one.get_active().ability = Abilities::NONE;
    assert_eq!(maxima(&state, outrage), before);
    check(before[1], before[1] * 3 / 2, 279.72);
}

#[test]
fn restoring_tera_normal_makes_knock_off_plausible_after_illusion() {
    let mut state = State::default();
    state.side_one.attack_boost = -1;
    let actor = state.side_one.get_active();
    actor.attack = 339;
    actor.types = (FIGHTING, TYPELESS);
    actor.ability = Abilities::IRONFIST;
    let target = state.side_two.get_active();
    target.types = (NORMAL, GHOST);
    target.ability = Abilities::ILLUSION;
    target.item = Items::CHOICESPECS;
    target.defense = 140;
    let knock = MOVES[&Choices::KNOCKOFF].clone();
    let before = maxima(&state, knock.clone())[0];
    assert_eq!(before, 268);
    let target = state.side_two.get_active();
    target.terastallized = true;
    target.tera_type = NORMAL;
    check(before, maxima(&state, knock)[0], 113.4);
}

#[test]
fn replacing_protean_with_battle_bond_makes_ice_beam_plausible() {
    let mut state = State::default();
    let actor = state.side_one.get_active();
    actor.special_attack = 305;
    actor.types = (WATER, DARK);
    actor.ability = Abilities::PROTEAN;
    actor.item = Items::LIFEORB;
    let target = state.side_two.get_active();
    target.types = (WATER, FAIRY);
    target.special_defense = 268;
    let beam = MOVES[&Choices::ICEBEAM].clone();
    let before = maxima(&state, beam.clone())[0];
    assert_eq!(before, 84);
    state.side_one.get_active().ability = Abilities::BATTLEBOND;
    check(before, maxima(&state, beam)[0], 48.9944);
}
