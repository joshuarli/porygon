#[path = "../src/interrupt.rs"]
mod interrupt;

use pikapro::{Battle, BattleEvent, BattleOptions, BattleRng, Format, Progress, Request, Seed, SideId};
use pikapro_conformance::{Replay, Scenario, check_replay_channels, compare, compare_requests, normalize,
    render_raw, renderer, scenario_json};
use pikapro_protocol::{Perspective, parse_choice_for, side_id};
use pikapro_view::{OwnMoves, OwnOverlay};
use porygon::{Outcome, Shard, Teams, archive, contract::{Stream, stream_seed}, teams::OPPONENT_MASK};
use std::{env, fmt::Write, fs, path::Path};

type Result<T> = std::result::Result<T, String>;

const HELP: &str = "oracle emit ARCHIVE NEW_DIR | oracle check ARCHIVE DIR
  Export Gen 9 OU Sets records with explicit chance draws or check Showdown captures.
  Requires a complete replay of both sides. The oracle runs separately with oracle_draws.mjs.
  Ctrl-C discards uncommitted work after the current game (130), twice stops immediately.
  Example: oracle emit probes/search/evidence/v8-21k cases
  See docs/qualification.md for the pinned capture command.";

#[derive(Default)]
struct Triggers {
    moves: usize,
    locked: usize,
    trapped: usize,
    maybe_trapped: usize,
    recharge: usize,
    reviving: usize,
    tera: usize,
}

impl Triggers {
    fn observe(&mut self, battle: &Battle, seat: SideId) {
        let own = OwnOverlay::from_request(&battle.request_data(seat));
        self.reviving += usize::from(own.mons.iter().any(|p| p.reviving));
        if let Some(active) = own.active[0] {
            self.moves += 1;
            self.tera += usize::from(active.can_terastallize.is_some());
            self.trapped += usize::from(active.trapped);
            self.maybe_trapped += usize::from(active.maybe_trapped);
            self.locked += usize::from(matches!(active.moves, OwnMoves::Locked(_)));
            self.recharge += usize::from(matches!(active.moves, OwnMoves::Recharge));
        }
    }
}

struct Game {
    scenario: Scenario,
    replay: Replay,
    triggers: Triggers,
    words: Vec<u32>,
}

fn words(seed: Seed, events: &[BattleEvent]) -> Result<Vec<u32>> {
    let mut random = BattleRng::new(seed);
    let mut result = Vec::new();
    for event in events {
        let BattleEvent::Rng { bound, result: observed } = *event else { continue };
        let word = random.next_u32();
        let scaled = if bound == 0 { word } else { ((u64::from(word) * u64::from(bound)) >> 32) as u32 };
        if scaled != observed { return Err(format!("draw {} changed", result.len())); }
        result.push(word);
    }
    if result.is_empty() { return Err("missing random trace".into()); }
    Ok(result)
}

impl Game {
    fn replay(source: &Teams, tape: &Shard) -> Result<Self> {
        if !tape.matches_source("sets") || tape.swapped { return Err("expected unswapped Sets".into()); }
        let key = tape.match_seed;
        let teams = [source.generate(stream_seed(key, Stream::Teams))?,
            source.generate(stream_seed(key ^ OPPONENT_MASK, Stream::Teams))?];
        let seed = Seed::fast(stream_seed(key, Stream::Battle));
        let scenario = Scenario {
            format: Format::gen9_ou(), teams: teams.clone(), listed: Some(teams.clone()),
            seed: [0; 4], team_seeds: None,
            choices: tape.decisions.iter().map(|d| (d.side, d.choice.clone())).collect(),
            nicknames: [Vec::new(), Vec::new()], shiny: [Vec::new(), Vec::new()],
        };
        let mut battle = Battle::new(scenario.format.clone(), teams, BattleOptions::new(seed).with_rng_trace())
            .map_err(|e| format!("team: {e:?}"))?;
        let render = renderer(&scenario, Perspective::Omniscient);
        let requests = |battle: &Battle| -> Vec<String> {
            if battle.is_over() { return Vec::new(); }
            SideId::BOTH.into_iter().map(|s| format!("|request|{}|{}", side_id(s),
                render.request_json(&battle.request_data(s)))).collect()
        };
        let mut chunk_ends = vec![battle.events().len()];
        let mut sent = vec![requests(&battle)];
        let mut triggers = Triggers::default();
        for d in &tape.decisions {
            if d.request as usize != chunk_ends.len() || battle.request(d.side) == Request::Wait {
                return Err(format!("unexpected decision {}", d.request));
            }
            triggers.observe(&battle, d.side);
            let choice = parse_choice_for(&battle, d.side, &d.choice, &[]).map_err(|e| format!("choice: {e:?}"))?;
            let progress = battle.submit(d.side, choice).map_err(|e| format!("submit: {e:?}"))?;
            if progress == Progress::Resolved {
                chunk_ends.push(battle.events().len());
                sent.push(requests(&battle));
            }
        }
        let result = battle.result().ok_or("incomplete game")?;
        let outcome = match result.winner {
            Some(SideId::P1) => Outcome::P1,
            Some(SideId::P2) => Outcome::P2,
            None => Outcome::Draw,
        };
        if outcome != tape.outcome || result.turns != tape.turns { return Err("terminal drift".into()); }
        let words = words(seed, battle.events())?;
        Ok(Self { scenario, replay: Replay { battle, chunk_ends, requests: sent }, triggers, words })
    }

    fn json(&self) -> Result<String> {
        let mut text = scenario_json(&self.scenario, "gen9ou");
        if text.pop() != Some('}') { return Err("bad scenario serialization".into()); }
        write!(text, ",\"draws\":{:?}}}", self.words).map_err(|e| e.to_string())?;
        Ok(text)
    }

    fn check(&self, path: &Path) -> Result<String> {
        let meta = path.metadata().map_err(|e| format!("{path:?}: {e}"))?;
        if !meta.is_file() || meta.len() > 16*1024*1024 { return Err("invalid capture size or type".into()); }
        let theirs: Vec<_> = fs::read_to_string(path).map_err(|e| e.to_string())?.lines().map(str::to_owned).collect();
        let ours = render_raw(&self.scenario, &self.replay);
        if let Some(diff) = compare(&ours, &theirs, true) {
            return Err(format!("mechanics line {}: {diff}", diff.index+1));
        }
        if let Some(diff) = compare_requests(&ours, &theirs) {
            return Err(format!("request: {diff}"));
        }
        if let Some((side,diff)) = check_replay_channels(&self.scenario, &self.replay, &normalize(&theirs,true), true) {
            return Err(format!("{side:?} line {}: {diff}", diff.index+1));
        }
        let t = &self.triggers;
        let requests = self.replay.requests.iter().map(Vec::len).sum::<usize>();
        let reveals = ours.iter().filter(|line| line.starts_with("|replace|")).count();
        Ok(format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", self.words.len(), requests,
            self.scenario.choices.len(), t.moves, t.trapped, t.maybe_trapped, t.locked, t.recharge,
            t.reviving, t.tera, reveals))
    }
}

fn process(emit: bool, input: &Path, directory: &Path) -> Result<u64> {
    let source = Teams::gen9ou_sets()?;
    let mut summary = String::from("seed\tmatch\tdraws\trequests\tchoices\tmoves\ttrapped\tmaybe_trapped\tlocked\trecharge\treviving\ttera\treplace\n");
    let n = archive::visit(input, |tape, _| {
        if interrupt::pending() { return Err("interrupted".into()); }
        let key = format!("{}-{}", tape.match_seed, tape.match_id);
        let game = Game::replay(&source, tape).map_err(|e| format!("{key}: {e}"))?;
        if emit {
            fs::write(directory.join(format!("{key}.json")), game.json()?).map_err(|e| format!("{key}: {e}"))?;
        } else {
            let row = game.check(&directory.join(format!("{key}.trace"))).map_err(|e| format!("{key}: {e}"))?;
            writeln!(summary, "{}\t{}\t{row}", tape.match_seed, tape.match_id).map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
    if interrupt::pending() { return Err("interrupted".into()); }
    if n == 0 { return Err("empty archive".into()); }
    if !emit { print!("{summary}"); }
    Ok(n)
}

fn export(input: &Path, output: &Path) -> Result<u64> {
    if output.try_exists().map_err(|e| e.to_string())? { return Err(format!("{output:?} exists")); }
    let stage = output.with_file_name(format!(".oracle-{}.pending", std::process::id()));
    fs::create_dir(&stage).map_err(|e| format!("{stage:?}: {e}"))?;
    let result = process(true, input, &stage).and_then(|n| {
        fs::rename(&stage, output).map_err(|e| format!("{output:?}: {e}"))?;
        Ok(n)
    });
    if result.is_err() {
        fs::remove_dir_all(&stage).map_err(|e| format!("cleaning {stage:?}: {e}"))?;
    }
    result
}

fn usage() -> ! {
    eprintln!("{HELP}");
    std::process::exit(2)
}

fn main() -> Result<()> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    if args.iter().any(|x| x == "--help" || x == "-h") { println!("{HELP}"); return Ok(()); }
    let [command, input, output] = args.as_slice() else { usage() };
    interrupt::watch_signals().map_err(|e| e.to_string())?;
    let result = match command.to_str() {
        Some("emit") => export(input.as_ref(), output.as_ref()),
        Some("check") => process(false, input.as_ref(), output.as_ref()),
        _ => usage(),
    };
    interrupt::checkpoint();
    eprintln!("{} games", result?);
    Ok(())
}

#[test]
fn check_raw_and_bounded_draws() {
    let seed = Seed::fast(99);
    let mut rng = BattleRng::new(seed);
    let a = rng.next_u32();
    let b = rng.random(100);
    let mut events = [BattleEvent::Rng { bound: 0, result: a }, BattleEvent::Rng { bound: 100, result: b }];
    let mut same = BattleRng::new(seed);
    assert_eq!(words(seed, &events).unwrap(), [same.next_u32(),same.next_u32()]);
    events[1] = BattleEvent::Rng { bound: 100, result: (b+1)%100 };
    assert!(words(seed,&events).is_err());
    assert!(words(seed,&[]).is_err());
}
