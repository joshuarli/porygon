//! The command line: one table drives parsing and help.

use std::ffi::OsString;
use std::fmt::Write;
use std::path::PathBuf;
use std::time::Duration;

use pikapro::Regulation;
use pikapro::RegulationFormatKind;

use crate::agents::AgentKind;
use crate::seeds::MatchSeed;

pub const DEFAULT_FORMAT: &str = "gen9championsvgc2026regmd";
const DEFAULT_BUDGET_MS: u32 = 1000;
/// The canonical format ids `--format` resolves to, Champions doubles first.
pub const FORMATS: [&str; 4] = [
    "gen9championsvgc2026regmd",
    "gen9championsbssregmd",
    "gen9randomdoublesbattle",
    "gen9randombattle",
];
const RANDOM_FORMATS: [&str; 2] = ["gen9randomdoublesbattle", "gen9randombattle"];
pub const VERSION: &str =
    concat!("porygon-play ", env!("CARGO_PKG_VERSION"), " (git ", env!("PORYGON_PLAY_REVISION"), ")");

/// Resolves a `--format` value to a canonical format id: `champions` is
/// Champions doubles in `regulation` (the current one by default), a
/// regulation's Showdown id reads as that regulation, and the random
/// battles keep their ids.
pub fn resolve_format(value: &str, regulation: Regulation) -> Option<String> {
    let lowered = value.to_ascii_lowercase();
    let champions = |kind: RegulationFormatKind| Some(regulation.showdown_id(kind).to_owned());
    match lowered.as_str() {
        "champions" | "championsvgc" => champions(RegulationFormatKind::Vgc),
        "championsbss" => champions(RegulationFormatKind::Bss),
        "random-doubles" => Some("gen9randomdoublesbattle".into()),
        "random-battle" => Some("gen9randombattle".into()),
        _ => match Regulation::from_showdown_id(&lowered) {
            Some((_, RegulationFormatKind::VgcBestOf3)) => None,
            Some((found, kind)) => Some(found.showdown_id(kind).to_owned()),
            None => RANDOM_FORMATS.contains(&lowered.as_str()).then(|| lowered.clone()),
        },
    }
}

/// The regulation a `--regulation` value names (`md`, `m-d`, `mc`, `m-c`).
pub fn regulation_named(value: &str) -> Option<Regulation> {
    match value.to_ascii_lowercase().replace('-', "").as_str() {
        "md" => Some(Regulation::MD),
        "mc" => Some(Regulation::MC),
        _ => None,
    }
}

fn is_champions(format: &str) -> bool {
    Regulation::from_showdown_id(format).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flag {
    Agent,
    BudgetMs,
    Format,
    Regulation,
    Team,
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

const SPECS: [Spec; 11] = [
    Spec { flag: Flag::Agent, name: "agent", value: Some("ID"), help: "opponent to play against" },
    Spec {
        flag: Flag::BudgetMs,
        name: "budget-ms",
        value: Some("N"),
        help: "longest a searching opponent thinks about one choice, in milliseconds",
    },
    Spec { flag: Flag::Format, name: "format", value: Some("ID"), help: "battle format" },
    Spec {
        flag: Flag::Regulation,
        name: "regulation",
        value: Some("ID"),
        help: "Champions regulation for a Champions format",
    },
    Spec {
        flag: Flag::Team,
        name: "team",
        value: Some("FILE"),
        help: "your Champions team file (Showdown text export or packed team); Champions formats only",
    },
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
    pub regulation: Option<Regulation>,
    pub team: Option<PathBuf>,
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
        regulation: None,
        team: None,
        seed: None,
        port: 0,
        records: None,
        open_browser: true,
    };
    let mut format_given: Option<String> = None;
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
                let raw = value.to_str().unwrap_or_default().to_owned();
                format_given = Some(raw);
            }
            Flag::Regulation => {
                let regulation = value.to_str().and_then(regulation_named);
                options.regulation =
                    Some(regulation.ok_or_else(|| invalid("a Champions regulation: mc, md"))?);
            }
            Flag::Team => options.team = Some(value.into()),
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
    if let Some(raw) = &format_given {
        let regulation = options.regulation.unwrap_or(Regulation::CURRENT);
        options.format = resolve_format(raw, regulation)
            .ok_or_else(|| format!("--format {raw}: expected {}", format_choices()))?;
    } else if let Some(regulation) = options.regulation {
        options.format = regulation.showdown_id(RegulationFormatKind::Vgc).into();
    }
    if options.regulation.is_some() && !is_champions(&options.format) {
        return Err("--regulation needs a Champions format".into());
    }
    if options.team.is_some() && !is_champions(&options.format) {
        return Err("--team needs a Champions format".into());
    }
    let mut operands = operands.into_iter();
    let Some(command) = operands.next() else {
        if seen.contains(&Flag::BudgetMs) && !options.agent.takes_budget() {
            return Err(format!("the {} opponent takes no --budget-ms", options.agent.id()));
        }
        return Ok(Invocation::Play(options));
    };
    if command != "replay" {
        return Err(format!("unknown command {}", command.display()));
    }
    if let Some(flag) = seen.first() {
        let spec = SPECS.iter().find(|spec| spec.flag == *flag).expect("every flag has a spec");
        return Err(format!("replay takes no --{}", spec.name));
    }
    match (operands.next(), operands.next()) {
        (Some(record), None) => Ok(Invocation::Replay(record.into())),
        _ => Err("replay takes one argument: replay RECORD".into()),
    }
}

fn format_choices() -> &'static str {
    "champions, championsbss, gen9championsvgc2026regmd, gen9championsvgc2026regmc, \
     gen9randomdoublesbattle, gen9randombattle"
}

pub fn help() -> String {
    let mut text = String::from(
        "Play a Pokémon battle against Porygon in your browser. The default is Pokémon Champions \
         doubles in the current regulation.\n\n\
         Usage: porygon-play [OPTIONS]\n       \
                porygon-play replay RECORD\n\n\
         Commands:\n  \
           replay RECORD    play a saved battle again and check that it reproduces exactly\n\n\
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
            Flag::Format => format!(": {} [default: {DEFAULT_FORMAT}]", format_choices()),
            Flag::Regulation => format!(": mc, md [default: {}]", Regulation::CURRENT.name()),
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
           porygon-play replay battle.json\n\n\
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
        assert_eq!(examples.len(), 4);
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
        assert_eq!((spaced.agent, spaced.budget), (AgentKind::Ace, Duration::from_secs(1)));
        assert_eq!((spaced.format.as_str(), spaced.open_browser), ("gen9championsvgc2026regmd", true));
    }

    #[test]
    fn champions_is_the_default_and_regulations_resolve() {
        let format_of = |line: &str| match parse_line(line) {
            Ok(Invocation::Play(options)) => options.format,
            other => panic!("{line}: {other:?}"),
        };
        assert_eq!(format_of(""), "gen9championsvgc2026regmd");
        assert_eq!(format_of("--format champions"), "gen9championsvgc2026regmd");
        assert_eq!(format_of("--format champions --regulation md"), "gen9championsvgc2026regmd");
        assert_eq!(format_of("--format champions --regulation mc"), "gen9championsvgc2026regmc");
        assert_eq!(format_of("--regulation M-C"), "gen9championsvgc2026regmc");
        assert_eq!(format_of("--format gen9championsvgc2026regmc"), "gen9championsvgc2026regmc");
        assert_eq!(format_of("--format gen9randomdoublesbattle"), "gen9randomdoublesbattle");
        assert_eq!(format_of("--format random-battle"), "gen9randombattle");
    }

    #[test]
    fn bad_arguments_are_refused() {
        for line in [
            "--bogus", "--seed", "--seed -1", "--seed 1 --seed 2", "--port 70000", "--agent champion",
            "--format gen9ou", "--format gen9championsvgc2026regmdbo3", "--no-open=yes", "--budget-ms 0",
            "--agent random --budget-ms 5", "--regulation xx", "--regulation md --format gen9randombattle",
            "--team team.txt --format gen9randombattle", "extra", "replay", "replay a b", "--seed 1 replay a",
        ] {
            assert!(parse_line(line).is_err(), "{line}");
        }
        assert_eq!(parse_line("replay a --help"), Ok(Invocation::Help));
    }
}
