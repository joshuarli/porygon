//! The command line: one table drives parsing and help.

use std::ffi::OsString;
use std::fmt::Write;
use std::path::PathBuf;
use std::time::Duration;

use crate::agents::AgentKind;
use crate::seeds::MatchSeed;

pub const DEFAULT_FORMAT: &str = "gen9randomdoublesbattle";
const DEFAULT_BUDGET_MS: u32 = 1000;
/// The formats whose teams the engine generates.
pub const FORMATS: [&str; 2] = [DEFAULT_FORMAT, "gen9randombattle"];
pub const VERSION: &str =
    concat!("porygon-play ", env!("CARGO_PKG_VERSION"), " (git ", env!("PORYGON_PLAY_REVISION"), ")");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flag {
    Agent,
    BudgetMs,
    Format,
    Seed,
    Port,
    Records,
    NoOpen,
    Help,
    Version,
}

struct Spec {
    flag: Flag,
    name: &'static str,
    value: Option<&'static str>,
    help: &'static str,
}

const SPECS: [Spec; 9] = [
    Spec { flag: Flag::Agent, name: "agent", value: Some("ID"), help: "opponent to play against" },
    Spec {
        flag: Flag::BudgetMs,
        name: "budget-ms",
        value: Some("N"),
        help: "longest a searching opponent thinks about one choice, in milliseconds",
    },
    Spec { flag: Flag::Format, name: "format", value: Some("ID"), help: "battle format" },
    Spec {
        flag: Flag::Seed,
        name: "seed",
        value: Some("N"),
        help: "64-bit seed of the first battle; without it, and for every later battle, seeds are fresh",
    },
    Spec { flag: Flag::Port, name: "port", value: Some("N"), help: "loopback port [default: any free port]" },
    Spec {
        flag: Flag::Records,
        name: "records",
        value: Some("DIR"),
        help: "where completed battles are saved [default: ${XDG_DATA_HOME:-~/.local/share}/porygon/human-play]",
    },
    Spec { flag: Flag::NoOpen, name: "no-open", value: None, help: "print the URL without opening a browser" },
    Spec { flag: Flag::Help, name: "help", value: None, help: "show this help" },
    Spec { flag: Flag::Version, name: "version", value: None, help: "show the version" },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayOptions {
    pub agent: AgentKind,
    pub budget: Duration,
    pub format: String,
    pub seed: Option<MatchSeed>,
    pub port: u16,
    pub records: Option<PathBuf>,
    pub open_browser: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invocation {
    Help,
    Version,
    Play(PlayOptions),
    Replay(PathBuf),
    /// Serves a saved battle and what Porygon makes of it.
    Review { record: PathBuf, options: PlayOptions },
}

/// Parses the arguments after the program name.
///
/// # Errors
///
/// Returns a message naming the argument that is unknown, repeated, missing or invalid.
pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Invocation, String> {
    let mut arguments = arguments.into_iter();
    let mut options = PlayOptions {
        agent: AgentKind::default(),
        budget: Duration::from_millis(DEFAULT_BUDGET_MS.into()),
        format: DEFAULT_FORMAT.into(),
        seed: None,
        port: 0,
        records: None,
        open_browser: true,
    };
    let mut seen: Vec<Flag> = Vec::new();
    let mut operands: Vec<OsString> = Vec::new();
    while let Some(argument) = arguments.next() {
        let text = argument.to_str().unwrap_or("");
        if text == "--" {
            operands.extend(arguments.by_ref());
            break;
        }
        if !text.starts_with('-') {
            operands.push(argument);
            continue;
        }
        let (name, attached) = match text.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (text, None),
        };
        let name = if name == "-h" { "--help" } else { name };
        let spec = SPECS
            .iter()
            .find(|spec| name.strip_prefix("--") == Some(spec.name))
            .ok_or_else(|| format!("unknown option {name}"))?;
        if seen.contains(&spec.flag) {
            return Err(format!("{name} is given twice"));
        }
        seen.push(spec.flag);
        let value = match (spec.value, attached) {
            (Some(_), Some(value)) => OsString::from(value),
            (Some(value), None) => arguments.next().ok_or_else(|| format!("{name} needs a value: {name} {value}"))?,
            (None, Some(_)) => return Err(format!("{name} takes no value")),
            (None, None) => OsString::new(),
        };
        let invalid = |expected: &str| format!("{name} {}: expected {expected}", value.display());
        match spec.flag {
            Flag::Help => return Ok(Invocation::Help),
            Flag::Version => return Ok(Invocation::Version),
            Flag::Agent => {
                let agent = value.to_str().and_then(AgentKind::from_id);
                options.agent = agent.ok_or_else(|| invalid(&agents().join(", ")))?;
            }
            Flag::BudgetMs => {
                let budget = value.to_str().and_then(|value| value.parse::<u32>().ok()).filter(|budget| *budget > 0);
                let budget = budget.ok_or_else(|| invalid("a number from 1 to 2^32-1"))?;
                options.budget = Duration::from_millis(budget.into());
            }
            Flag::Format => {
                let format = FORMATS.into_iter().find(|format| value == *format);
                options.format = format.ok_or_else(|| invalid(&FORMATS.join(", ")))?.into();
            }
            Flag::Seed => {
                let seed = value.to_str().and_then(|value| value.parse().ok());
                options.seed = Some(MatchSeed(seed.ok_or_else(|| invalid("a number from 0 to 2^64-1"))?));
            }
            Flag::Port => {
                let port = value.to_str().and_then(|value| value.parse().ok());
                options.port = port.ok_or_else(|| invalid("a number from 0 to 65535"))?;
            }
            Flag::Records => options.records = Some(value.into()),
            Flag::NoOpen => options.open_browser = false,
        }
    }
    let mut operands = operands.into_iter();
    let Some(command) = operands.next() else {
        if seen.contains(&Flag::BudgetMs) && !options.agent.takes_budget() {
            return Err(format!("the {} opponent takes no --budget-ms", options.agent.id()));
        }
        return Ok(Invocation::Play(options));
    };
    let (name, allowed): (_, &[Flag]) = match command.to_str() {
        Some("replay") => ("replay", &[]),
        Some("review") => ("review", &[Flag::Port, Flag::Records, Flag::NoOpen]),
        _ => return Err(format!("unknown command {}", command.display())),
    };
    if let Some(flag) = seen.iter().find(|flag| !allowed.contains(flag)) {
        let spec = SPECS.iter().find(|spec| spec.flag == *flag).expect("every flag has a spec");
        return Err(format!("{name} takes no --{}", spec.name));
    }
    let (Some(record), None) = (operands.next().map(PathBuf::from), operands.next()) else {
        return Err(format!("{name} takes one argument: {name} RECORD"));
    };
    Ok(if name == "replay" { Invocation::Replay(record) } else { Invocation::Review { record, options } })
}

pub fn help() -> String {
    let mut text = String::from(
        "Play a Pokémon random battle against Porygon in your browser.\n\n\
         Usage: porygon-play [OPTIONS]\n       \
                porygon-play replay RECORD\n       \
                porygon-play review RECORD [--port N] [--no-open]\n\n\
         Commands:\n  \
           replay RECORD    play a saved battle again and check that it reproduces exactly\n  \
           review RECORD    show a saved battle and what Porygon would have done\n\n\
         Options:\n",
    );
    for spec in SPECS {
        let name = match spec.value {
            Some(value) => format!("--{} {value}", spec.name),
            None if spec.flag == Flag::Help => "-h, --help".into(),
            None => format!("--{}", spec.name),
        };
        let choices = match spec.flag {
            Flag::Agent => format!(": {} [default: {}]", agents().join(", "), AgentKind::default().id()),
            Flag::Format => format!(": {} [default: {DEFAULT_FORMAT}]", FORMATS.join(", ")),
            Flag::BudgetMs => format!(" [default: {DEFAULT_BUDGET_MS}]"),
            _ => String::new(),
        };
        writeln!(text, "  {name:<15}  {}{choices}", spec.help).expect("writing to a string cannot fail");
    }
    text.push_str(
        "\nExamples:\n  \
           porygon-play --agent max-power\n  \
           porygon-play --budget-ms 200\n  \
           porygon-play --seed 42 --no-open\n  \
           porygon-play replay battle.json\n  \
           porygon-play review battle.json\n\n\
         Ctrl-C stops the service and abandons an unfinished battle; the process then dies by that\n\
         signal, which a shell reports as status 130. Press it again to stop without waiting.\n\
         Completed battles are already saved.\n",
    );
    text
}

fn agents() -> [&'static str; AgentKind::ALL.len()] {
    AgentKind::ALL.map(AgentKind::id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_line(line: &str) -> Result<Invocation, String> {
        parse(line.split_whitespace().map(OsString::from))
    }

    #[test]
    fn every_example_in_the_help_parses() {
        let help = help();
        let examples: Vec<&str> = help
            .lines()
            .skip_while(|line| *line != "Examples:")
            .filter_map(|line| line.strip_prefix("  porygon-play "))
            .collect();
        assert_eq!(examples.len(), 5);
        for example in examples {
            assert!(!matches!(parse_line(example), Err(_) | Ok(Invocation::Help)), "{example}");
        }
    }

    #[test]
    fn options_accept_both_spellings_and_keep_defaults() {
        let Ok(Invocation::Play(spaced)) = parse_line("--seed 18446744073709551615 --port 8080") else {
            panic!("a play invocation");
        };
        assert_eq!(parse_line("--seed=18446744073709551615 --port=8080"), Ok(Invocation::Play(spaced.clone())));
        assert_eq!(spaced.seed, Some(MatchSeed(u64::MAX)));
        assert_eq!((spaced.agent, spaced.budget), (AgentKind::Strategist, Duration::from_secs(1)));
        assert_eq!((spaced.format.as_str(), spaced.open_browser), ("gen9randomdoublesbattle", true));
    }

    #[test]
    fn bad_arguments_are_refused() {
        for line in [
            "--bogus", "--seed", "--seed -1", "--seed 1 --seed 2", "--port 70000", "--agent champion",
            "--format gen9ou", "--no-open=yes", "--budget-ms 0", "--agent random --budget-ms 5", "extra", "replay", "replay a b", "--seed 1 replay a",
            "review", "review a b", "review a --seed 1", "review a --agent random", "replay a --port 1",
        ] {
            assert!(parse_line(line).is_err(), "{line}");
        }
        assert_eq!(parse_line("replay a --help"), Ok(Invocation::Help));
        let Ok(Invocation::Review { record, options }) = parse_line("review a --port 80 --no-open") else {
            panic!("a review");
        };
        assert_eq!((record, options.port, options.open_browser), (PathBuf::from("a"), 80, false));
    }
}
