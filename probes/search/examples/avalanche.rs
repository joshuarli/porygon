use poke_engine::{
    choices::{Choices, MOVES},
    engine::generate_instructions::calculate_both_damage_rolls,
    state::State,
};
use std::{io, str::FromStr};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut lines = io::stdin().lines();
    let actor = lines.next().ok_or("missing Avalanche side")??;
    let prior = lines.next().ok_or("missing preceding move")??;
    let mut state = State::deserialize(&lines.next().ok_or("missing donor state")??);
    let hit = MOVES.get(&Choices::from_str(&prior).map_err(|_| "unknown hit")?)
        .ok_or("missing hit")?.clone();
    let avalanche = MOVES[&Choices::AVALANCHE].clone();
    // Avalanche checks only whether the other side dealt positive damage.
    let rolls = match actor.as_str() {
        "user" => {
            state.side_two.damage_dealt.damage = 1;
            calculate_both_damage_rolls(&state, avalanche, hit, false).0
        }
        "opponent" => {
            state.side_one.damage_dealt.damage = 1;
            calculate_both_damage_rolls(&state, hit, avalanche, true).1
        }
        _ => return Err("unknown Avalanche side".into()),
    };
    let [normal, critical] = rolls.as_deref().ok_or("no damage")? else {
        return Err("expected ordinary and critical damage".into());
    };
    println!("{normal} {critical}");
    Ok(())
}
