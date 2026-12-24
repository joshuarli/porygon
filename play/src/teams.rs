//! Teams for formats without a team generator: legal rental teams drawn from
//! the pinned engine's competitive Sets pool, and imported teams checked by
//! the pinned validator before they reach a battle.

use pikapro::Format;
use pikapro::LevelRule;
use pikapro::Regulation;
use pikapro::RegulationFormatKind;
use pikapro_protocol::TeamSheet;
use pikapro_protocol::import_team;
use pikapro_protocol::pack_team;
use pikapro_protocol::unpack_team;
use pikapro_teams::Mode;
use pikapro_teams::TeamGenerator;
use pikapro_validate::ValidationFormat;
use pikapro_validate::Validator;

/// A generator of legal rental teams for one Champions format and regulation.
pub fn rental_generator(format: &Format) -> Result<TeamGenerator, String> {
    TeamGenerator::new(format, Mode::Sets).map_err(|error| error.to_string())
}

/// One rental team for `seed`, packed for the battle stream.
pub fn rental_team(generator: &TeamGenerator, seed: &str) -> Result<String, String> {
    let team = generator.team(rental_seed(seed)).map_err(|error| error.to_string())?;
    Ok(pack_team(&TeamSheet::new(team), generator.format()))
}

fn rental_seed(seed: &str) -> u64 {
    seed.split(',')
        .nth(1)
        .and_then(|chunk| u64::from_str_radix(chunk, 16).ok())
        .unwrap_or_default()
}

/// Whether `format` is a Champions format, and its regulation.
pub fn champions(format: &Format) -> Option<(Regulation, RegulationFormatKind)> {
    format.regulation_format()
}

/// Imports `text` (a Showdown text export, or a packed team) as a legal team
/// of `format`, packed for the battle stream. Champions battles adjust every
/// Pokémon to the format's level, so imported sets are set to that level
/// before validation.
pub fn import_validated(format: &Format, text: &str) -> Result<String, String> {
    let mut team = if text.contains('\n') {
        import_team(text, format).map_err(|error| error.to_string())?
    } else {
        unpack_team(text.trim(), format).map_err(|error| error.to_string())?.team
    };
    if let LevelRule::Adjust(level) = format.level {
        for set in &mut team.sets {
            set.level = level;
        }
    }
    let validation = ValidationFormat::for_format(format)
        .ok_or_else(|| format!("no legality rules for {}", format.id))?;
    let validator = Validator::new(validation);
    if let Err(problems) = validator.validate(&team) {
        let messages = validator.messages(&problems).join("; ");
        return Err(format!("the team is not legal in {}: {messages}", format.id));
    }
    Ok(pack_team(&TeamSheet::new(validator.played(&team)), format))
}
