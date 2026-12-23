//! Independently written opponents. Each runs in `tools/doubles_rival.py`, outside the program, and
//! reads only its own side's channel.

use std::env;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Write;
use std::process::Child;
use std::process::ChildStdin;
use std::process::ChildStdout;
use std::process::Command;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

const ADAPTER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/doubles_rival.py");

#[derive(Clone, Copy, Debug)]
pub enum RivalKind {
    PokeEnv,
    ShowdownBrain,
}

impl RivalKind {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "poke-env" => Some(Self::PokeEnv),
            "showdown-brain" => Some(Self::ShowdownBrain),
            _ => None,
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
        command.args(["-I", ADAPTER]);
        match kind {
            RivalKind::PokeEnv => command.arg("poke-env"),
            RivalKind::ShowdownBrain => command
                .args(["showdown-brain", "--brain"])
                .arg(env::var("PLAY_RIVAL_BRAIN").expect("PLAY_RIVAL_BRAIN names the showdown-brain checkout")),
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
