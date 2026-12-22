#[path = "avalanche/rolls.rs"]
mod rolls;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut lines = std::io::stdin().lines();
    let actor = match lines.next().ok_or("missing Avalanche side")??.as_str() {
        "user" => rolls::Actor::User,
        "opponent" => rolls::Actor::Opponent,
        _ => return Err("unknown Avalanche side".into()),
    };
    let prior = lines.next().ok_or("missing preceding move")??;
    let state = lines.next().ok_or("missing donor state")??;
    let [normal, critical] = rolls::calculate(actor, &prior, &state)?;
    println!("{normal} {critical}");
    Ok(())
}
