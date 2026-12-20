//! Team sources: authored fixtures and pikapro-teams generation.
//!
//! Generated teams are the production path. `pikapro-teams` draws
//! legal Gen 9 OU teams from a 64-bit seed; the generator is
//! `Send + Sync` and caches legal moves per species, so one
//! generator can be shared across workers.

use pikapro::Format;
use pikapro_protocol::{TeamSheet, import_sheet};
use pikapro_teams::{Mode, TeamGenerator};
use pikapro_validate::{SetInfo, check_preset};

pub fn validate_team(source: &str) -> Result<pikapro::Team, String> {
    let fmt = Format::gen9_ou();
    let sheet = import_sheet(source, &fmt).map_err(|e| format!("import: {e}"))?;
    if sheet.team.sets.len() != 6 {
        return Err("team must contain exactly six sets".into());
    }
    let info: Vec<_> = sheet.team.sets.iter().zip(&sheet.extras)
        .map(|(set, extra)| SetInfo::new(set, &extra.name, extra.shiny)).collect();
    let checked = check_preset(&fmt, &sheet.team, &info);
    if !checked.messages.is_empty() {
        return Err(format!("donor legality: {}", checked.messages.join("; ")));
    }
    Ok(checked.team)
}

/// Legacy replay mapping. Seeds related by this mask exchange the same two teams.
pub const OPPONENT_MASK: u64 = 0x5eed;

pub struct Teams {
    generator: TeamGenerator,
}

impl Teams {
    pub fn gen9ou_sets() -> Result<Self, String> {
        TeamGenerator::new(&Format::gen9_ou(), Mode::Sets)
            .map(Self::new)
            .map_err(|e| format!("team generator: {e}"))
    }

    pub fn gen9ou_uniform() -> Result<Self, String> {
        TeamGenerator::new(&Format::gen9_ou(), Mode::Uniform)
            .map(Self::new)
            .map_err(|e| format!("team generator: {e}"))
    }

    pub fn new(generator: TeamGenerator) -> Self {
        Self { generator }
    }

    /// Deterministic team for a 64-bit seed. Same seed, same team,
    /// on any platform (the generator is seeded, not wall-clock).
    pub fn generate(&self, seed: u64) -> Result<pikapro::Team, String> {
        self.generator
            .generate(seed)
            .map(|g| g.team)
            .map_err(|e| format!("team generation: {e}"))
    }

    pub fn mode(&self) -> Mode {
        self.generator.mode()
    }
}

/// Export a generated team as Showdown export text, for files and
/// human inspection.
pub fn export_team(team: &pikapro::Team) -> String {
    pikapro_protocol::export_sheet(&TeamSheet::new(team.clone()), &Format::gen9_ou())
}
