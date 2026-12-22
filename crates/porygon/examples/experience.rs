//! Export verified Gen 9 OU opening decisions for the offline experimental catalog.
use pikapro::{BattleRng, Choice, LegalActions, Request, SlotAction, data::to_id};
use pikapro_protocol::format_choice;
use pikapro_view::{OwnMoves, PlayerView};
use porygon::{Manifest, Runner, Shard, Teams, agent::Agent, agents::Heuristic, archive,
              contract::{DONOR_REV, Fnv1a, ORACLE_REV, Stream, stream_seed}, shard::hex, teams::OPPONENT_MASK};
use std::{io::{self, Write}, path::Path, sync::{Mutex, OnceLock}};

#[path = "experience/actions.rs"]
mod actions;

const HELP: &str = "experience export ARCHIVE FIRST COUNT
  Check a contiguous experimental Sets heuristic archive and stream the opening catalog to stdout.
  Keep the final digest and counts. The catalog records accepted selections, including switches.
  Example: cargo run --release --offline --locked -p porygon --example experience -- export games 1000 128

experience compare MANIFEST
  Read seat-prefixed opening rows from stdin. Replay every offered turn-one choice using the recorded policy.
  Use python3 tools/kb.py compare DATABASE LEAD [RIVAL] to supply matching rows and aggregate effects.";
const SCHEMA: &str = "experimental-openings-1";
const SOURCE: &str = "pikapro-teams:sets";

type Result<T> = std::result::Result<T,String>;

#[derive(Default)]
struct Observer {
    roster: OnceLock<String>,
    first: Mutex<Option<(String,String)>>,
}

fn selection(view: &PlayerView<'_>, action: SlotAction) -> Option<String> {
    let dex = view.public.config.dex;
    match action {
        SlotAction::Move { index, gimmick, .. } => {
            let name = match view.own.active[0]?.moves {
                OwnMoves::Moves(moves) => dex.move_(moves.get(index as usize)?.id).name,
                OwnMoves::Locked(id) => dex.move_(id).name,
                OwnMoves::Struggle => "Struggle",
                OwnMoves::Recharge => return Some("recharge".into()),
            };
            Some(format!("{}:{}",if gimmick.is_some() { "tera" } else { "move" },to_id(name)))
        }
        SlotAction::Switch(i) => {
            let id = view.own.mons.get(i as usize)?.species;
            Some(format!("switch:{}",to_id(dex.species(id).name)))
        }
        SlotAction::Pass => None,
    }
}

impl Agent for Observer {
    fn name(&self) -> &str { Heuristic.name() }

    fn decide(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let choice = Heuristic.decide(view,legal,rng)?;
        match choice {
            Choice::Team(order) if order.len()==6 => {
                let roster = order.iter().map(|&i| {
                    let species = view.own.mons.get(i as usize)?.species;
                    Some(to_id(view.public.config.dex.species(species).name))
                }).collect::<Option<Vec<_>>>()?;
                self.roster.set(roster.join(",")).ok()?;
            }
            Choice::Actions([action,SlotAction::Pass]) if view.turn()==1 && legal.request()==Request::Move => {
                let mut observed = self.first.lock().ok()?;
                if observed.is_some() && !view.own.updated { return None; }
                *observed = Some((format_choice(&choice,1),selection(view,action)?));
            }
            _ => {}
        }
        Some(choice)
    }
}

impl Observer {
    fn opening(self, decision: &porygon::contract::Decision) -> Result<(String,String)> {
        let roster = self.roster.into_inner().ok_or("missing preview")?;
        let (choice,label) = self.first.into_inner().map_err(|_| "lost selection")?.ok_or("missing move")?;
        if decision.request!=2 || choice!=decision.choice { return Err("unmatched opening".into()); }
        Ok((roster,label))
    }
}

fn row(source: &Teams, manifest: &Manifest, tape: &Shard, seed: u64) -> Result<String> {
    if tape.match_seed!=seed || tape.swapped || tape.manifest_hash!=manifest.hash() {
        return Err("unexpected range, side or policy".into());
    }
    let teams = [source.generate(stream_seed(seed,Stream::Teams))?,
                 source.generate(stream_seed(seed ^ OPPONENT_MASK,Stream::Teams))?];
    let a = Observer::default();
    let b = Observer::default();
    let game = Runner::new([&a,&b]).run(teams,seed,None)?;
    if &Shard::new(manifest,seed,false,game.outcome,game.turns,game.decisions)!=tape {
        return Err("heuristic tape drift".into());
    }
    description(tape,a,b)
}

fn description(tape: &Shard, a: Observer, b: Observer) -> Result<String> {
    let seed = tape.match_seed;
    let decisions = tape.decisions.len();
    let (p1,x) = a.opening(tape.decisions.get(2).ok_or("no first decision")?)?;
    let (p2,y) = b.opening(tape.decisions.get(3).ok_or("no second decision")?)?;
    Ok(format!("{seed}\t{}\t{}\t{}\t{}\t{decisions}\t{p1}\t{p2}\t{x}\t{y}\n",
        seed.min(seed ^ OPPONENT_MASK),tape.match_id,tape.outcome.as_str(),tape.turns))
}

fn export(path: &Path, first: u64, count: u64, mut out: impl Write) -> Result<()> {
    let end = first.checked_add(count).filter(|&n| n>first && n<=i64::MAX as u64).ok_or("bad seed range")?;
    let source = Teams::gen9ou_sets()?;
    let mut manifest = Manifest::gen9ou(SOURCE,Heuristic.name());
    let mut hash = Fnv1a::new();
    hash.write(include_bytes!("experience.rs"));
    hash.write(include_bytes!("../../../Cargo.lock"));
    let mut next = first;
    let n = archive::visit(path,|tape,_| {
        if next==first {
            manifest = manifest.clone().for_replay(tape.manifest_hash)?;
            writeln!(out,"{SCHEMA}\tgen9ou\t{SOURCE}\t{}\t{DONOR_REV}\t{ORACLE_REV}\t{}\t{first}\t{count}",
                Heuristic.name(),hex(&manifest.hash())).map_err(|e| e.to_string())?;
        }
        if next>=end { return Err("extra game".into()); }
        let line = row(&source,&manifest,tape,next).map_err(|e| format!("seed {next}: {e}"))?;
        hash.write(&tape.encode());
        hash.write(line.as_bytes());
        out.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
        next += 1;
        Ok(())
    })?;
    if next!=end || n!=count { return Err("incomplete seed range".into()); }
    writeln!(out,"end\t{count}\t{}",hex(&hash.digest())).and_then(|()| out.flush()).map_err(|e| e.to_string())
}

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [cmd] if cmd=="--help" || cmd=="-h" => { println!("{HELP}"); Ok(()) }
        [cmd,id] if cmd=="compare" => actions::compare(id,io::stdin().lock(),io::stdout().lock()),
        [cmd,path,first,count] if cmd=="export" => export(Path::new(path),
            first.parse().map_err(|_| HELP)?,count.parse().map_err(|_| HELP)?,io::BufWriter::new(io::stdout().lock())),
        _ => Err(HELP.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_choices_are_bound_to_preview_order_and_the_entire_tape() {
        let source = Teams::gen9ou_sets().unwrap();
        let seed = 589824059;
        let m = Manifest::gen9ou(SOURCE,Heuristic.name());
        let teams = [seed,seed ^ OPPONENT_MASK].map(|key| source.generate(stream_seed(key,Stream::Teams)).unwrap());
        let result = Runner::new([&Heuristic;2]).run(teams,seed,None).unwrap();
        let mut tape = Shard::new(&m,seed,false,result.outcome,result.turns,result.decisions);
        let data = row(&source,&m,&tape,seed).unwrap();
        assert!(data.contains("\toricorio,blaziken,tentacruel,toedscruel,clawitzer,golem\t"));
        assert!(data.ends_with("\tswitch:golem\tmove:powergem\n"));
        assert!(row(&source,&m,&tape,seed+1).is_err());
        tape.swapped = true;
        assert!(row(&source,&m,&tape,seed).is_err());
        tape.swapped = false;
        tape.decisions.pop();
        assert!(row(&source,&m,&tape,seed).is_err());
    }

    #[test]
    fn invalid_ranges_never_emit_a_receipt() {
        for (first,count) in [(1,0),(u64::MAX,2),(i64::MAX as u64,4)] {
            let mut buffer = Vec::new();
            assert!(export(Path::new("."),first,count,&mut buffer).is_err());
            assert!(buffer.is_empty());
        }
    }
}
