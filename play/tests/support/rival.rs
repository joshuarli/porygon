//! Independently written opponents. Each runs in an adapter in `tools`, outside the program, and reads
//! only its own side's channel.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Write;
use std::path::PathBuf;
use std::process::Child;
use std::process::ChildStdin;
use std::process::ChildStdout;
use std::process::Command;
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;

use pikapro::Format;
use pikapro::data::to_id;
use pikapro_teams::Mode;
use pikapro_teams::TeamGenerator;
use serde::Deserialize;
use serde_json::json;

const ADAPTER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/doubles_rival.py");
const FOUL_PLAY_ADAPTER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/foul_play_rival.py");

#[derive(Clone, Copy, Debug)]
pub enum RivalKind {
    PokeEnv,
    ShowdownBrain,
    /// Foul Play, with the milliseconds it searches each world it samples.
    FoulPlay(u16),
}

/// The sets of 100,000 generated Random Battle teams, counted in the form Foul Play reads.
fn random_sets() -> &'static PathBuf {
    static SETS: OnceLock<PathBuf> = OnceLock::new();
    SETS.get_or_init(|| {
        let format = Format::by_id("gen9randombattle").expect("a known format");
        let generator = TeamGenerator::new(&format, Mode::Sets).expect("a team generator");
        let mut counts: BTreeMap<String, BTreeMap<String, u32>> = BTreeMap::new();
        for seed in 0..100_000 {
            for set in generator.team(seed).expect("a team").sets {
                let item = set.item.map_or("", |item| format.dex.item(item).name);
                let ability = format.dex.ability(set.ability).name;
                let moves = set.moves.iter().map(|id| to_id(format.dex.move_(*id).name));
                let mut traits = vec![set.level.to_string(), to_id(item), to_id(ability)];
                traits.extend(moves);
                traits.resize(7, String::new());
                traits.extend(set.tera_type.map(|tera| to_id(tera.name())));
                let species = to_id(format.dex.species(set.species).name);
                *counts.entry(species).or_default().entry(traits.join(",")).or_default() += 1;
            }
        }
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("random-sets.json");
        let partial = path.with_extension(std::process::id().to_string());
        fs::write(&partial, serde_json::to_vec(&counts).expect("JSON")).expect("a written set file");
        fs::rename(partial, &path).expect("a finished set file");
        path
    })
}

impl RivalKind {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "poke-env" => Some(Self::PokeEnv),
            "showdown-brain" => Some(Self::ShowdownBrain),
            _ => id.strip_prefix("foul-play-")?.parse().ok().map(Self::FoulPlay),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Answer {
    pub choice: Option<String>,
    cpu_ns: u64,
    /// How often the agent drew a random legal choice instead of deciding.
    pub random: usize,
}

impl Answer {
    pub fn cpu(&self) -> Duration {
        Duration::from_nanos(self.cpu_ns)
    }
}

/// One running opponent, which plays one battle at a time.
pub struct Rival {
    process: Child,
    commands: Option<ChildStdin>,
    answers: BufReader<ChildStdout>,
    /// The pinned sources it reported.
    pub identity: String,
}

impl Rival {
    pub fn start(kind: RivalKind) -> Self {
        let python = env::var("PLAY_RIVAL_PYTHON").expect("PLAY_RIVAL_PYTHON names a Python with the pinned packages");
        let mut command = Command::new(python);
        command.arg("-I");
        match kind {
            RivalKind::PokeEnv => command.args([ADAPTER, "poke-env"]),
            RivalKind::ShowdownBrain => command
                .args([ADAPTER, "showdown-brain", "--brain"])
                .arg(env::var("PLAY_RIVAL_BRAIN").expect("PLAY_RIVAL_BRAIN names the showdown-brain checkout")),
            RivalKind::FoulPlay(ms) => command
                .arg(FOUL_PLAY_ADAPTER)
                .arg(env::var("PLAY_RIVAL_FOUL").expect("PLAY_RIVAL_FOUL names the Foul Play checkout"))
                .arg(random_sets())
                .arg(ms.to_string()),
        };
        let mut process = command
            .env("OMP_NUM_THREADS", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the opponent starts");
        let commands = process.stdin.take();
        let mut answers = BufReader::new(process.stdout.take().expect("a piped output"));
        let mut identity = String::new();
        answers.read_line(&mut identity).expect("a readable opponent");
        assert!(!identity.is_empty(), "the opponent stopped before it was ready");
        Self { process, commands, answers, identity: identity.trim_end().into() }
    }

    pub fn sit(&mut self, format: &str, name: &str, seed: u64) {
        self.ask(&json!({"format": format, "name": name, "seed": seed}));
    }

    pub fn read(&mut self, lines: &[String]) -> Answer {
        self.ask(&json!({"lines": lines}))
    }

    fn ask(&mut self, command: &serde_json::Value) -> Answer {
        writeln!(self.commands.as_mut().expect("an open opponent"), "{command}").expect("a listening opponent");
        let mut answer = String::new();
        self.answers.read_line(&mut answer).expect("a readable opponent");
        serde_json::from_str(&answer).unwrap_or_else(|error| panic!("the opponent answered {answer:?}: {error}"))
    }
}

impl Drop for Rival {
    fn drop(&mut self) {
        self.commands = None;
        self.process.wait().expect("the opponent ends with its input");
    }
}
