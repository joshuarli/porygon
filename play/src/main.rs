use std::env;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::ExitCode;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use porygon_play::cli;
use porygon_play::cli::Invocation;
use porygon_play::cli::PlayOptions;
use porygon_play::http::Asset;
use porygon_play::http::Server;
use porygon_play::record::BattleRecord;
use porygon_play::seeds::MatchSeed;
use porygon_play::table::Table;
use porygon_play::table::TableConfig;
use signal_hook::consts::SIGHUP;
use signal_hook::consts::SIGINT;
use signal_hook::consts::SIGQUIT;
use signal_hook::consts::SIGTERM;
use signal_hook::flag;
use signal_hook::iterator::Signals;
use signal_hook::low_level;

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

const STOP_SIGNALS: [i32; 4] = [SIGHUP, SIGINT, SIGQUIT, SIGTERM];

fn main() -> ExitCode {
    let invocation = match cli::parse(env::args_os().skip(1)) {
        Ok(invocation) => invocation,
        Err(message) => {
            eprintln!("porygon-play: {message}\nTry 'porygon-play -h'.");
            return ExitCode::from(2);
        }
    };
    let done = match invocation {
        Invocation::Help => {
            print!("{}", cli::help());
            Ok(())
        }
        Invocation::Version => {
            println!("{}", cli::VERSION);
            Ok(())
        }
        Invocation::Play(options) => play(options),
        Invocation::Replay(path) => replay(&path),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("porygon-play: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Serves battles until a signal arrives, then cleans up and dies by that signal.
fn play(options: PlayOptions) -> Result<(), String> {
    let mut signals = watch_signals().map_err(|error| error.to_string())?;
    let seed = match options.seed {
        Some(seed) => seed,
        None => MatchSeed::fresh().map_err(|error| error.to_string())?,
    };
    let records = options.records.map_or_else(default_records, Ok)?;
    let team = match &options.team {
        Some(path) => {
            let format = pikapro::Format::by_id(&options.format)
                .ok_or_else(|| format!("the engine does not play {}", options.format))?;
            let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
            let packed = porygon_play::teams::import_validated(&format, &text)?;
            println!("Using your team from {}.", path.display());
            Some(packed)
        }
        None => None,
    };
    let config = TableConfig { format: options.format, agent: options.agent, budget: options.budget, records, team };
    let table = Arc::new(Table::open(config, seed)?);
    let server = Server::start(options.port, ASSETS, Arc::clone(&table))
        .map_err(|error| format!("cannot listen on port {}: {error}", options.port))?;
    println!("Porygon Play: {}\nPress Ctrl-C to stop.", server.url());
    let opener = if options.open_browser { open_browser(&server.url()) } else { None };
    let signal = signals.forever().next();
    eprintln!("\nStopping.");
    drop(server);
    table.close();
    if let Some(mut opener) = opener {
        // Reaps the opener. One that is still running has become the player's browser: leave it open.
        let _ = opener.try_wait();
    }
    match signal {
        Some(signal) => low_level::emulate_default_handler(signal).map_err(|error| error.to_string()),
        None => Ok(()),
    }
}

/// The first signal is delivered to the returned iterator; a second one kills the process.
fn watch_signals() -> std::io::Result<Signals> {
    let stopping = Arc::new(AtomicBool::new(false));
    for signal in STOP_SIGNALS {
        flag::register_conditional_default(signal, Arc::clone(&stopping))?;
        flag::register(signal, Arc::clone(&stopping))?;
    }
    Signals::new(STOP_SIGNALS)
}

fn replay(path: &Path) -> Result<(), String> {
    let record = BattleRecord::read(path)?;
    record.verify().map_err(|reason| format!("{}: {reason}", path.display()))?;
    println!("verified: {} turns, {} decisions", record.turns, record.decisions.len());
    Ok(())
}

fn default_records() -> Result<PathBuf, String> {
    let absolute = |name: &str| env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let data = absolute("XDG_DATA_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".local/share")))
        .ok_or("neither XDG_DATA_HOME nor HOME is set; pass --records DIR")?;
    Ok(data.join("porygon/human-play"))
}

/// A missing browser is normal on a headless host: the URL is already printed.
fn open_browser(url: &str) -> Option<Child> {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let started =
        Command::new(opener).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    if started.is_err() {
        println!("No browser was opened; visit the URL above.");
    }
    started.ok()
}
