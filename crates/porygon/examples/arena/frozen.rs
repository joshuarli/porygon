use pikapro::{Format,Team};
use porygon::{Teams,contract::{stream_seed,Stream}};

pub(super) const FINAL: &str = "linear-6666cff397ff5235bd40c4061e02699ffdbfa4251f816364647ed81a61774fbc";

pub(super) fn compose(sets: &Teams, uniform: &Teams, seed: u64) -> Result<Option<Team>, String> {
    use pikapro_validate::{SetInfo, check_preset};
    let a = sets.generate(stream_seed(seed, Stream::Teams))?;
    let b = uniform.generate(stream_seed(seed ^ (1 << 48), Stream::Teams))?;
    let team = Team::new(a.sets.iter().zip(&b.sets).take(3)
        .flat_map(|(x,y)| [x.clone(), y.clone()]).collect());
    let info: Vec<_> = team.sets.iter().map(|s| SetInfo::new(s, "", false)).collect();
    let check = check_preset(&Format::gen9_ou(), &team, &info);
    Ok((check.messages.is_empty() && check.team == team).then_some(team))
}

pub(super) fn epoch64() -> Result<porygon::policy::Policy, String> {
    let mut fields = include_str!("../../tests/fixtures/epoch64.txt").split_whitespace();
    if fields.next() != Some(FINAL) { return Err("wrong checkpoint".into()); }
    let weights = fields.map(str::parse::<f64>).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    Ok(porygon::policy::Policy::new(weights.try_into().map_err(|_| "wrong epoch width")?))
}
