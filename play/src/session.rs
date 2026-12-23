//! One authoritative battle, spoken to only through each side's own Showdown channel.

use std::fmt;

use pikapro::Choice;
use pikapro::SideId;
use pikapro_protocol::Perspective;
use pikapro_protocol::choice::parse_choice_for;
use pikapro_server::format;
use pikapro_server::stream;
use pikapro_server::stream::BattleStream;
use pikapro_server::stream::Message;
use pikapro_server::stream::StreamOptions;
use porygon::contract::Decision;
use porygon::contract::Fnv1a;
use porygon::contract::Outcome;
use serde_json::json;

use crate::contract::FormatInfo;
use crate::seeds::BattleSeeds;

/// The longest choice accepted. A full doubles choice with nicknames is far shorter.
const MAX_CHOICE_BYTES: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    /// A Showdown format id that the pinned engine plays.
    pub format: String,
    pub names: [String; 2],
    pub seeds: BattleSeeds,
    /// Packed teams for formats without a team generator.
    pub teams: Option<[String; 2]>,
}

impl Setup {
    /// The battle stream commands that start this battle, here or on Showdown.
    pub fn commands(&self) -> String {
        let mut commands = format!(">start {}", json!({"formatid": self.format, "seed": self.seeds.battle}));
        for side in SideId::BOTH {
            let index = side.index();
            let mut player = json!({"name": self.names[index], "seed": self.seeds.teams[index]});
            if let Some(teams) = &self.teams {
                player["team"] = json!(teams[index]);
            }
            commands.push_str(&format!("\n>player {} {player}", side_name(side)));
        }
        commands
    }
}

/// What one side learns: lines of its own channel, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SideOutput {
    pub lines: Vec<String>,
}

/// What a step of the battle told each side.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub sides: [SideOutput; 2],
    /// The unfiltered log, for trusted verification only.
    pub omniscient: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    pub outcome: Outcome,
    pub turns: u16,
    pub decisions: Vec<Decision>,
    /// A digest of the omniscient log without its wall-clock lines.
    pub log_digest: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubmitError {
    /// The text is not a choice at all.
    Malformed,
    /// The battle refused the choice. `Step` holds what the side was told, which can include an
    /// updated request.
    Refused { message: String, step: Step },
    Engine(String),
}

impl fmt::Display for SubmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("not a Showdown choice"),
            Self::Refused { message, .. } | Self::Engine(message) => f.write_str(message),
        }
    }
}

pub struct Session {
    stream: BattleStream,
    names: [String; 2],
    digest: Fnv1a,
    decisions: Vec<Decision>,
    accepted: [Option<String>; 2],
    logged_inputs: usize,
    resolved_requests: u32,
}

impl Session {
    pub fn start(setup: &Setup) -> Result<(Self, Step), String> {
        if setup.names[0] == setup.names[1] {
            return Err("the players need different names".into());
        }
        let mut session = Self {
            stream: BattleStream::new(StreamOptions::default()),
            names: setup.names.clone(),
            digest: Fnv1a::new(),
            decisions: Vec::new(),
            accepted: [None, None],
            logged_inputs: 0,
            resolved_requests: 0,
        };
        let step = session.write(&setup.commands())?;
        if session.stream.battle().is_none() {
            return Err(format!("{} did not start", setup.format));
        }
        session.logged_inputs = session.stream.input_log().len();
        Ok((session, step))
    }

    /// Submits `side`'s choice. The battle resolves once every side that must act has chosen;
    /// until then the other side is told nothing.
    pub fn submit(&mut self, side: SideId, choice: &str) -> Result<Step, SubmitError> {
        if !is_choice_text(choice) {
            return Err(SubmitError::Malformed);
        }
        let step = self
            .write(&format!(">{} {choice}", side_name(side)))
            .map_err(SubmitError::Engine)?;
        let refusal = step.sides[side.index()]
            .lines
            .iter()
            .find_map(|line| line.strip_prefix("|error|"));
        if let Some(message) = refusal {
            return Err(SubmitError::Refused { message: message.to_owned(), step });
        }
        self.accepted[side.index()] = Some(choice.to_owned());
        self.record_resolution();
        Ok(step)
    }

    /// What `choice` would mean as `side`'s answer to its open request. `None` if it is not a legal
    /// answer, or names a Pokémon instead of counting it.
    pub fn read_choice(&self, side: SideId, choice: &str) -> Option<Choice> {
        parse_choice_for(self.stream.battle()?, side, choice, &[]).ok()
    }

    /// Whether `side` still has to choose.
    pub fn waiting_for(&self, side: SideId) -> bool {
        self.stream.waiting_for(side)
    }

    pub fn finished(&self) -> Option<Finished> {
        let winner = self.stream.winner()?;
        let outcome = if winner == self.names[0] {
            Outcome::P1
        } else if winner == self.names[1] {
            Outcome::P2
        } else {
            Outcome::Draw
        };
        Some(Finished {
            outcome,
            turns: self.stream.battle().map_or(0, |battle| battle.turn()),
            decisions: self.decisions.clone(),
            log_digest: self.digest.digest(),
        })
    }

    fn write(&mut self, commands: &str) -> Result<Step, String> {
        let written = self.stream.write(commands);
        let mut step = Step::default();
        for message in self.stream.drain() {
            match message {
                Message::Update(data) => {
                    for side in SideId::BOTH {
                        let lines = stream::extract(&data, Perspective::Player(side));
                        step.sides[side.index()].lines.extend(lines);
                    }
                    for line in stream::extract(&data, Perspective::Omniscient) {
                        if !line.starts_with("|t:|") {
                            self.digest.write(line.as_bytes());
                            self.digest.write(b"\n");
                        }
                        step.omniscient.push(line);
                    }
                }
                Message::SideUpdate { side, data } => {
                    let lines = data.split('\n').map(str::to_owned);
                    step.sides[side.index()].lines.extend(lines);
                }
                // These carry both teams or the private input log.
                Message::End(_) | Message::RequestedData(_) | Message::Replay(_) => {}
            }
        }
        written.map_err(|error| error.message)?;
        Ok(step)
    }

    /// Keeps the choices as they were sent. Showdown's input log rewrites them, and it refuses its
    /// own spelling of a move the user is locked into (`move phantomforce` "needs a target").
    fn record_resolution(&mut self) {
        let logged = self.stream.input_log().len();
        if logged == self.logged_inputs {
            return;
        }
        self.logged_inputs = logged;
        self.resolved_requests += 1;
        for side in SideId::BOTH {
            if let Some(choice) = self.accepted[side.index()].take() {
                self.decisions.push(Decision { request: self.resolved_requests, side, choice });
            }
        }
    }
}

/// Plays recorded decisions again and returns the result the battle reaches.
pub fn replay(setup: &Setup, decisions: &[Decision]) -> Result<Finished, String> {
    let (mut session, _) = Session::start(setup)?;
    for (index, decision) in decisions.iter().enumerate() {
        if session.finished().is_some() {
            return Err(format!("decision {index} follows the end of the battle"));
        }
        session
            .submit(decision.side, &decision.choice)
            .map_err(|error| format!("decision {index}: {error}"))?;
    }
    session.finished().ok_or_else(|| "the recorded decisions do not finish the battle".into())
}

pub fn format_info(id: &str) -> Option<FormatInfo> {
    let resolved = format::resolve(id)?;
    Some(FormatInfo {
        id: id.to_owned(),
        active_per_side: u8::try_from(resolved.format.active_per_side()).ok()?,
    })
}

pub fn side_name(side: SideId) -> &'static str {
    match side {
        SideId::P1 => "p1",
        SideId::P2 => "p2",
    }
}

/// Keeps stream commands out of a choice: a line break would start a new command, and `undo` is a
/// command of its own.
fn is_choice_text(choice: &str) -> bool {
    let first = choice.split([' ', ',']).next().unwrap_or("");
    choice.len() <= MAX_CHOICE_BYTES
        && matches!(first, "move" | "switch" | "team" | "pass" | "default")
        && choice.bytes().all(|byte| (b' '..=b'~').contains(&byte))
}
