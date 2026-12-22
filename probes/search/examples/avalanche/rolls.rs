use poke_engine::{
    choices::{Choices, MOVES},
    engine::generate_instructions::calculate_both_damage_rolls,
    state::State,
};
use std::str::FromStr;

pub enum Actor { User, Opponent }

pub fn calculate(actor: Actor, prior: &str, encoded: &str) -> Result<[i16; 2], &'static str> {
    let key = Choices::from_str(prior).map_err(|_| "unknown hit")?;
    if key == Choices::NONE { return Err("missing hit"); }
    let hit = MOVES.get(&key).ok_or("missing hit")?.clone();
    let avalanche = MOVES[&Choices::AVALANCHE].clone();
    let mut state = State::deserialize(encoded);
    // Avalanche checks only whether the other side dealt positive damage.
    let rolls = match actor {
        Actor::User => {
            state.side_two.damage_dealt.damage = 1;
            calculate_both_damage_rolls(&state, avalanche, hit, false).0
        }
        Actor::Opponent => {
            state.side_one.damage_dealt.damage = 1;
            calculate_both_damage_rolls(&state, hit, avalanche, true).1
        }
    };
    rolls.ok_or("no damage")?.try_into().map_err(|_| "expected ordinary and critical damage")
}
