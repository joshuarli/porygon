#[path = "packed/protocol.rs"]
mod protocol;
#[path = "packed/checkpoint.rs"]
mod checkpoint;
#[cfg(test)]
#[path = "packed/moves.rs"]
mod moves;

use pikapro::{BattleRng,Choice,Format,LegalActions};
use pikapro_view::PlayerView;
use pikapro_protocol::{export_sheet, import_sheet, pack_team};
use porygon::{Runner, Search, agent::Agent, agents::{Heuristic,Random}, contract::DONOR_REV,
              engine::RecordedBattle, play_verified};
use protocol::{Registration, SCRIPT_LIMIT, TEAM_LIMIT, read, replay};
use std::{env, fmt::Write, process::ExitCode};

type Result<T> = std::result::Result<T,String>;

const HELP: &str = "Exchange experimental Gen 9 OU teams and battle commands.
Usage:
  packed pack gen9ou SHEET
  packed unpack gen9ou PACKED
  packed play gen9ou SEED P1_TEAM P2_TEAM P1_AGENT P2_AGENT
  packed commands gen9ou SEED P1_TEAM P2_TEAM P1_AGENT P2_AGENT [COMMAND_PREFIX]
  packed replay gen9ou SEED P1_TEAM P2_TEAM COMMANDS
  packed save gen9ou SEED P1_TEAM P2_TEAM COMMAND_PREFIX
  packed resume gen9ou SNAPSHOT COMMAND_SUFFIX
Use canonical Showdown exports for pack and one packed line per team file for play.
Agents are random, heuristic or search. Play and replay print only the spectator log.
Commands writes both sides' private submitted choices for offline reproduction.
With a prefix, validate and force its choices first. Agent draws start after each seat's last scripted choice.
Save accepts an unfinished prefix ending at any submitted choice, including mid-turn.
Keep snapshots private. Resume consumes the remaining choices and prints the spectator log.
Example:
  packed pack gen9ou probes/pikapro/fixtures/side-1.txt > first.team
  packed pack gen9ou probes/pikapro/fixtures/side-2.txt > second.team
  packed play gen9ou 42 first.team second.team random heuristic";

impl Registration {
    fn pack(text: &str,format: &Format) -> Result<String> {
        let sheet = import_sheet(text,format).map_err(|e| e.to_string())?;
        let exported = export_sheet(&sheet,format);
        if !text.trim_end().lines().map(str::trim_end).eq(exported.trim_end().lines()) {
            return Err("expected canonical Showdown export with no unrecognized or omitted fields".into());
        }
        let line = pack_team(&sheet,format);
        if Self::packed(&line,format)?.sheet!=sheet { return Err("lossy packed team".into()); }
        Ok(line)
    }
}

fn player(name: &str) -> Result<Box<dyn Agent>> {
    match name {
        "random" => Ok(Box::new(Random)),
        "heuristic" => Ok(Box::new(Heuristic)),
        "search" => Ok(Box::new(Search::default())),
        _ => Err(format!("unknown agent {name}")),
    }
}

fn commands(game: &RecordedBattle) -> String {
    let mut script = String::new();
    for d in &game.decisions {
        writeln!(script,">p{} {}",d.side.index()+1,d.choice).unwrap();
    }
    script
}

struct Scripted<'a> {
    first: std::sync::Mutex<std::vec::IntoIter<Choice>>,
    next: &'a dyn Agent,
}

impl Agent for Scripted<'_> {
    fn name(&self) -> &str { "submitted-prefix" }

    fn decide(&self, view:&PlayerView<'_>, legal:&LegalActions, rng:&mut BattleRng) -> Option<Choice> {
        let forced = self.first.lock().ok()?.next();
        forced.or_else(||self.next.decide(view,legal,rng))
    }
}

fn continue_game(teams:&[Registration;2], seed:u64, players:[&dyn Agent;2], prefix:&str) -> Result<RecordedBattle> {
    let mut choices = [Vec::new(),Vec::new()];
    protocol::Session::start(teams,seed)?.submit(prefix,|side,action|choices[side.index()].push(action))?;
    let [left,right] = choices;
    let script = |first:Vec<Choice>,next| Scripted {first:std::sync::Mutex::new(first.into_iter()),next};
    let one = script(left,players[0]);
    let two = script(right,players[1]);
    let game = play_verified(&Runner::new([&one,&two]),teams.each_ref().map(|t|t.played.clone()),seed)?;
    if !commands(&game).lines().take(prefix.lines().count()).eq(prefix.lines()) {
        return Err("submitted prefix diverged".into());
    }
    Ok(game)
}

fn run(args: &[String]) -> Result<String> {
    let [op,format,args @ ..] = args else { return Err(HELP.into()) };
    if format!="gen9ou" { return Err(format!("unsupported format {format}")); }
    let fmt = Format::gen9_ou();
    let load = |path: &str| Registration::packed(&read(path,TEAM_LIMIT)?,&fmt);
    match (op.as_str(),args) {
        ("pack",[file]) => Ok(Registration::pack(&read(file,TEAM_LIMIT)?,&fmt)?+"\n"),
        ("unpack",[file]) => Ok(export_sheet(&load(file)?.sheet,&fmt)),
        ("resume",[snapshot,commands]) => {
            let suffix = read(commands,SCRIPT_LIMIT)?;
            let mut game = checkpoint::restore(&read(snapshot,checkpoint::LIMIT)?,suffix.len())?;
            game.apply(&suffix)?;
            game.finish().map(|(_,log)| log)
        }
        ("play"|"commands"|"replay"|"save",[seed,left,right,rest @ ..]) => {
            let seed = seed.parse::<u64>().map_err(|_| "expected a u64 match seed")?;
            let teams = [load(left)?,load(right)?];
            eprintln!("experimental gen9ou donor={DONOR_REV} seed={seed}");
            match (op.as_str(),rest) {
                ("replay",[file]) => replay(&teams,seed,&read(file,SCRIPT_LIMIT)?).map(|(_,log)| log),
                ("save",[file]) => checkpoint::save(&teams,seed,&read(file,SCRIPT_LIMIT)?),
                ("play"|"commands",[first,second,rest @ ..]) => {
                    let agents = [player(first)?,player(second)?];
                    let players = agents.each_ref().map(Box::as_ref);
                    let game = match rest {
                        [] => play_verified(&Runner::new(players),teams.each_ref().map(|t| t.played.clone()),seed)?,
                        [file] if op=="commands" => continue_game(&teams,seed,players,&read(file,SCRIPT_LIMIT)?)?,
                        _ => return Err(HELP.into()),
                    };
                    let script = commands(&game);
                    let (restored,log) = replay(&teams,seed,&script)?;
                    if game!=restored { return Err("spectator replay diverged".into()); }
                    if op=="commands" { Ok(script) } else { Ok(log) }
                }
                _ => Err(HELP.into()),
            }
        }
        _ => Err(HELP.into()),
    }
}

fn main() -> ExitCode {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if matches!(args.as_slice(),[arg] if arg=="--help" || arg=="-h") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(result) => { print!("{result}"); ExitCode::SUCCESS }
        Err(message) => { eprintln!("{message}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = include_str!("../../../probes/pikapro/fixtures/side-1.txt");
    const TWO: &str = include_str!("../../../probes/pikapro/fixtures/side-2.txt");

    fn register(text:&str) -> Registration {
        let f = Format::gen9_ou();
        let line = Registration::pack(text,&f).unwrap();
        Registration::packed(&line,&f).unwrap()
    }

    #[test]
    fn preserve_registration_order_and_display_fields() {
        let named = ONE.replacen("Garchomp","North (Garchomp)",1)
            .replacen("EVs:","Shiny: Yes\nTera Type: Steel\nEVs:",1);
        let f = Format::gen9_ou();
        for text in [ONE,TWO,&named] {
            let reg = register(text);
            assert_eq!(reg.sheet,import_sheet(text,&f).unwrap());
            let wire = pack_team(&reg.sheet,&f);
            assert_eq!(wire.split(']').count(),6);
            assert_eq!(register(&export_sheet(&reg.sheet,&f)).played,reg.played);
            assert_eq!(Registration::packed(&format!("{wire}\r\n"),&f).unwrap().sheet,reg.sheet);
        }
    }

    #[test]
    fn original_teams_choices_and_spectator_log_match_version_one() {
        let f = Format::gen9_ou();
        let left = include_str!("../tests/fixtures/packed-v1/1.team");
        let right = include_str!("../tests/fixtures/packed-v1/2.team");
        let script = include_str!("../tests/fixtures/packed-v1/commands");
        let public = include_str!("../tests/fixtures/packed-v1/spectator");
        assert_eq!(Registration::pack(ONE,&f).unwrap()+"\n",left);
        assert_eq!(Registration::pack(TWO,&f).unwrap()+"\n",right);
        let teams = [left,right].map(|s| Registration::packed(s,&f).unwrap());
        let runner = Runner::new([&Random,&Heuristic]);
        let game = play_verified(&runner,teams.each_ref().map(|t| t.played.clone()),42).unwrap();
        assert_eq!(commands(&game),script);
        assert_eq!(replay(&teams,42,script).unwrap(),(game,public.into()));
    }

    #[test]
    fn reject_malformed_or_illegal_teams_before_play() {
        let f = Format::gen9_ou();
        let line = Registration::pack(ONE,&f).unwrap();
        let first = line.split(']').next().unwrap();
        for bad in [format!("{line}\n{line}"),format!("{line}]"),format!("{line}]junk"),
                    first.to_owned(),[first;6].join("]"),line.replacen("RoughSkin","Blaze",1),
                    line.replacen("Garchomp","Garchomp\n",1),line.replacen("252","999",1)] {
            assert!(Registration::packed(&bad,&f).is_err(),"accepted {bad}");
        }
        for bad in [ONE.replace("Rough Skin","Blaze"),ONE.replace("Earthquake","Spore"),
                    ONE.replace("Jolly Nature","Ignored: fields\nJolly Nature")] {
            assert!(Registration::pack(&bad,&f).is_err());
        }
        assert!(run(&["play".into(),"gen8ou".into()]).unwrap_err().contains("unsupported format"));
        assert!(player("opaque").is_err());
    }

    #[test]
    fn finish_a_controlled_opening_without_changing_either_submission() {
        let teams = [register(ONE),register(TWO)];
        let play = |prefix:&str| continue_game(&teams,42,[&Heuristic,&Random],prefix);
        let partial = ">p1 team 213456\n>p2 team 341256\n>p1 move 1";
        let game = play(partial).unwrap();
        let all = commands(&game);
        assert!(all.starts_with(&format!("{partial}\n")));
        assert_eq!(game,play(&partial.replace('\n',"\r\n")).unwrap());
        assert_eq!(game,play(&all).unwrap());
        assert_eq!(game,replay(&teams,42,&all).unwrap().0);
        assert!(play(">p2 team 123456").is_err());
        assert!(play(&format!("{partial}\n>p2 move 9")).is_err());
        assert!(play(&format!("{all}>p1 move 1")).is_err());
    }

    #[test]
    fn spectator_round_trip_checks_seats_end_of_game_and_visibility() {
        let teams = [register(ONE),register(TWO)];
        for seed in [1,42,u64::MAX] {
            let runner = Runner::new([&Random,&Heuristic]);
            let game = play_verified(&runner,teams.each_ref().map(|t| t.played.clone()),seed).unwrap();
            let script = commands(&game);
            let (restored,public) = replay(&teams,seed,&script).unwrap();
            assert_eq!(restored,game);
            assert!(public.contains("|teampreview"));
            assert!(public.contains("|win|") || public.contains("|tie"));
            for private in ["|split|","|request|","|rng|",">p1 ",">p2 "] { assert!(!public.contains(private)); }
            assert!(replay(&teams,seed,&script.replacen(">p1 ",">p2 ",1)).is_err());
            assert!(replay(&teams,seed,&format!("{script}>p1 move 1\n")).is_err());
            assert!(replay(&teams,seed,script.lines().next().unwrap()).is_err());
            assert!(replay(&teams,seed,&script.replacen("team ","move ",1)).is_err());
        }
    }
}
