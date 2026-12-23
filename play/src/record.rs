//! Completed human battles, kept apart from every training, evaluation and qualification dataset.

use std::fs;
use std::fs::File;
use std::io;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

use pikapro::SideId;
use porygon::contract::DONOR_REV;
use porygon::contract::Decision;
use porygon::contract::Outcome;
use porygon::shard;
use serde::Deserialize;
use serde::Serialize;

use crate::contract::OpponentInfo;
use crate::seeds::BattleSeeds;
use crate::seeds::MatchSeed;
use crate::session;
use crate::session::Finished;
use crate::session::Setup;

pub const SCHEMA: u32 = 1;
/// Datasets elsewhere in Porygon never read this population.
pub const POPULATION: &str = "human-play";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BattleRecord {
    pub schema: u32,
    pub population: String,
    pub battle: String,
    pub started_unix: u64,
    pub format: String,
    pub engine: Engine,
    pub names: [String; 2],
    pub opponent: Opponent,
    pub seeds: Seeds,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teams: Option<[String; 2]>,
    pub decisions: Vec<RecordedDecision>,
    pub outcome: RecordedOutcome,
    pub turns: u16,
    pub log_digest: String,
    pub replay: ReplayStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Engine {
    pub pikapro: String,
    pub porygon_play: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Opponent {
    pub side: Side,
    pub agent: String,
    pub budget_ms: Option<u32>,
}

/// Seeds are text: JSON readers commonly lose 64-bit integers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seeds {
    pub match_seed: String,
    pub battle: String,
    pub teams: [String; 2],
    pub agent: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordedDecision {
    pub request: u32,
    pub side: Side,
    pub choice: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    P1,
    P2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordedOutcome {
    P1,
    P2,
    Draw,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReplayStatus {
    Verified,
    Diverged { reason: String },
}

/// What a finished battle was, besides the result the engine reports.
#[derive(Clone, Debug)]
pub struct Played<'a> {
    pub battle: &'a str,
    pub started_unix: u64,
    pub seed: MatchSeed,
    pub setup: &'a Setup,
    pub opponent: &'a OpponentInfo,
}

impl BattleRecord {
    /// Builds the record and replays it to fill in `replay`.
    pub fn try_new(played: &Played<'_>, finished: &Finished) -> Result<Self, String> {
        let setup = played.setup;
        let outcome = match finished.outcome {
            Outcome::P1 => RecordedOutcome::P1,
            Outcome::P2 => RecordedOutcome::P2,
            Outcome::Draw => RecordedOutcome::Draw,
            Outcome::Aborted => return Err("an aborted battle has no result to record".into()),
        };
        let mut record = Self {
            schema: SCHEMA,
            population: POPULATION.into(),
            battle: played.battle.into(),
            started_unix: played.started_unix,
            format: setup.format.clone(),
            engine: Engine {
                pikapro: DONOR_REV.into(),
                porygon_play: env!("PORYGON_PLAY_REVISION").into(),
            },
            names: setup.names.clone(),
            opponent: Opponent {
                side: Side::P2,
                agent: played.opponent.id.clone(),
                budget_ms: played.opponent.budget_ms,
            },
            seeds: Seeds {
                match_seed: played.seed.0.to_string(),
                battle: setup.seeds.battle.clone(),
                teams: setup.seeds.teams.clone(),
                agent: setup.seeds.agent.to_string(),
            },
            teams: setup.teams.clone(),
            decisions: finished.decisions.iter().map(RecordedDecision::from_decision).collect(),
            outcome,
            turns: finished.turns,
            log_digest: shard::hex(&finished.log_digest),
            replay: ReplayStatus::Verified,
        };
        if let Err(reason) = record.verify() {
            record.replay = ReplayStatus::Diverged { reason };
        }
        Ok(record)
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let record: Self =
            serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        if record.schema != SCHEMA {
            return Err(format!("{}: schema {} is not supported", path.display(), record.schema));
        }
        Ok(record)
    }

    /// Replays the battle from its seeds and decisions and compares everything it recorded.
    pub fn verify(&self) -> Result<(), String> {
        if self.engine.pikapro != DONOR_REV {
            return Err(format!("recorded with engine {}, this is {DONOR_REV}", self.engine.pikapro));
        }
        let decisions = self.decisions();
        let replayed = session::replay(&self.setup()?, &decisions)?;
        if replayed.decisions != decisions {
            return Err("the replay resolved different decisions".into());
        }
        let outcome = match self.outcome {
            RecordedOutcome::P1 => Outcome::P1,
            RecordedOutcome::P2 => Outcome::P2,
            RecordedOutcome::Draw => Outcome::Draw,
        };
        if replayed.outcome != outcome || replayed.turns != self.turns {
            return Err("the replay ended differently".into());
        }
        if shard::hex(&replayed.log_digest) != self.log_digest {
            return Err("the replay's battle log differs".into());
        }
        Ok(())
    }

    pub fn setup(&self) -> Result<Setup, String> {
        Ok(Setup {
            format: self.format.clone(),
            names: self.names.clone(),
            seeds: BattleSeeds {
                battle: self.seeds.battle.clone(),
                teams: self.seeds.teams.clone(),
                agent: self.seeds.agent.parse().map_err(|_| "the agent seed is not a number")?,
            },
            teams: self.teams.clone(),
        })
    }

    pub fn decisions(&self) -> Vec<Decision> {
        self.decisions.iter().map(RecordedDecision::to_decision).collect()
    }

    /// Writes the record under `directory` and returns its path. A reader never sees a partial file.
    pub fn save(&self, directory: &Path) -> io::Result<PathBuf> {
        fs::create_dir_all(directory)?;
        let path = directory.join(format!("{}.json", self.battle));
        let partial = directory.join(format!(".{}.partial", self.battle));
        let mut file = File::create_new(&partial)?;
        let written = serde_json::to_writer_pretty(&mut file, self)
            .map_err(io::Error::from)
            .and_then(|()| file.write_all(b"\n"))
            .and_then(|()| file.sync_all())
            .and_then(|()| fs::hard_link(&partial, &path));
        let removed = fs::remove_file(&partial);
        written?;
        removed?;
        File::open(directory)?.sync_all()?;
        Ok(path)
    }
}

impl RecordedDecision {
    fn from_decision(decision: &Decision) -> Self {
        Self {
            request: decision.request,
            side: match decision.side {
                SideId::P1 => Side::P1,
                SideId::P2 => Side::P2,
            },
            choice: decision.choice.clone(),
        }
    }

    fn to_decision(&self) -> Decision {
        Decision {
            request: self.request,
            side: match self.side {
                Side::P1 => SideId::P1,
                Side::P2 => SideId::P2,
            },
            choice: self.choice.clone(),
        }
    }
}
