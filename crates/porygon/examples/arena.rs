//! Offline paired arena. Foul Play receives only its own Showdown channel.
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::Instant;

use pikapro::{Battle, BattleOptions, Format, Request, Seed, SideId, Team};
use pikapro_protocol::{Perspective, Renderer, format_choice, parse_choice_for};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};
use porygon::{Manifest, Outcome, Runner, Search, Shard, Teams, agent::Agent, agents::{Heuristic, Random},
    contract::{Decision, Stream, rng_for, stream_seed}, engine::MAX_REQUESTS, kb::Model, shard::hex, teams::OPPONENT_MASK};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Peer {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Peer {
    fn start(prior: &str, ms: u32) -> Result<(Self, String)> {
        let mut child = Command::new("python3").args(["tools/foul_play_match.py", prior, &ms.to_string()])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let output = BufReader::new(child.stdout.take().ok_or("missing pipe")?);
        let mut peer = Self { child, output };
        let greeting = peer.line()?;
        let fingerprint = greeting.strip_prefix("porygon-fp-1 ").ok_or("wrong peer version")?;
        if fingerprint.len() != 64 || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("invalid peer fingerprint".into());
        }
        Ok((peer, fingerprint.to_owned()))
    }

    fn line(&mut self) -> Result<String> {
        let mut line = String::new();
        (&mut self.output).take(256).read_line(&mut line)?;
        Ok(line.strip_suffix('\n').ok_or("peer closed or exceeded 255 bytes")?.to_owned())
    }

    fn ask(&mut self, lines: &[String], json: &str, id: u32) -> Result<(String, u64)> {
        let input = self.child.stdin.as_mut().ok_or("missing input")?;
        for line in lines {
            writeln!(input, "{line}")?;
        }
        writeln!(input, "|request|{},\"rqid\":{id}}}", json.strip_suffix('}').ok_or("invalid request")?)?;
        input.flush()?;
        let response = self.line()?;
        let mut fields = response.split('\t');
        if fields.next() != Some(&id.to_string()) {
            return Err("stale response".into());
        }
        let cpu = fields.next().ok_or("missing CPU")?.parse()?;
        let choice = fields.next().ok_or("missing decision")?;
        if fields.next().is_some() || choice.is_empty() {
            return Err("invalid decision".into());
        }
        Ok((choice.to_owned(), cpu))
    }
}

fn game(teams: [Team; 2], seed: u64, me: SideId, agent: &dyn Agent, peer: &mut Peer,
        manifest: &Manifest, dir: &Path, cap: u64) -> Result<Outcome> {
    let mut battle = Battle::new(Format::gen9_ou(), teams.clone(),
        BattleOptions::new(Seed::fast(stream_seed(seed, Stream::Battle))))?;
    let mut tracker = PublicTracker::for_format(battle.format());
    let renderer = Renderer::new(battle.format(), Perspective::Player(me.foe()));
    let mut rng = rng_for(seed, if me == SideId::P1 { Stream::AgentP1 } else { Stream::AgentP2 });
    let mut tape = Vec::new();
    let mut lines = Vec::new();
    let mut cpu = 0u64;
    let mut elapsed = std::time::Duration::ZERO;
    for request in 1..=MAX_REQUESTS + 1 {
        if let Some(result) = battle.result() {
            let replay = Runner::new([&Random, &Random]).run(teams, seed, Some(&tape))?;
            if replay.winner != result.winner || replay.turns != result.turns || replay.reason != result.reason
                || replay.decisions != tape {
                return Err("replay drift".into());
            }
            Shard::new(manifest, seed, false, replay.outcome, replay.turns, tape).write_atomic(dir)?;
            eprintln!("{seed} {me:?} {:?} {} turns native_wall_us={} fp_cpu_us={}",
                replay.outcome, replay.turns, elapsed.as_micros(), cpu / 1000);
            return Ok(replay.outcome);
        }
        if request > MAX_REQUESTS { break; }
        lines.extend(renderer.log(battle.events()));
        for event in battle.drain_events() { tracker.apply(&event); }
        let pending = SideId::BOTH.map(|s| battle.request(s) != Request::Wait);
        for side in SideId::BOTH.into_iter().filter(|s| pending[s.index()]) {
            let data = battle.request_data(side);
            let own = OwnOverlay::from_request(&data);
            let shown = pikapro::legal::shown_actions(&battle, side, &own.revealed());
            let choice = if side == me {
                let start = Instant::now();
                let choice = agent.decide(&PlayerView::new(side, &tracker, &own), &shown, &mut rng)
                    .ok_or("no native choice")?;
                let cost = start.elapsed();
                if cap != 0 && cost.as_nanos() > cap as u128 {
                    return Err("native decision exceeded CPU ceiling (wall upper bound)".into());
                }
                elapsed += cost;
                choice
            } else {
                let (raw, nanos) = peer.ask(&lines, &renderer.request_json(&data), request)?;
                lines.clear();
                if cap != 0 && nanos > cap {
                    return Err("Foul Play decision exceeded CPU ceiling".into());
                }
                cpu = cpu.checked_add(nanos).ok_or("CPU overflow")?;
                parse_choice_for(&battle, side, &raw, &[]).map_err(|e| format!("rejected {raw}: {e:?}"))?
            };
            if !shown.is_legal(&choice) { return Err("choice outside visible request".into()); }
            battle.submit(side, choice).map_err(|e| format!("submission failed {e:?}"))?;
            tape.push(Decision { request, side, choice: format_choice(&choice, 1) });
        }
    }
    Err("request cap".into())
}

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [policy, prior, budget, ceiling, first, count, out] = args.as_slice() else {
        return Err("arena random|heuristic|search|knowledge:FILE PRIOR SAMPLE_MS CAP_MS_OR_0 FIRST PAIRS OUT".into());
    };
    let cap = ceiling.parse::<u64>()?.checked_mul(1_000_000).ok_or("CPU cap overflow")?;
    let agent: Box<dyn Agent> = match policy.as_str() {
        "random" => Box::new(Random),
        "heuristic" => Box::new(Heuristic),
        "search" => Box::new(Search::default()),
        name if name.starts_with("knowledge:") => Box::new(Model::decode(&std::fs::read(&name[10..])?)?),
        _ => return Err("unknown policy".into()),
    };
    let first: u64 = first.parse()?;
    let n: u64 = count.parse()?;
    let ms: u32 = budget.parse()?;
    if !(1..=10000).contains(&n) || !(1..=1000).contains(&ms) { return Err("bad budget".into()); }
    let end = first.checked_add(n).ok_or("seed overflow")?;
    let dir = Path::new(out);
    let source = Teams::gen9ou_sets()?;
    let (mut peer, fingerprint) = Peer::start(prior, ms)?;
    std::fs::create_dir(dir)?;
    let mut code = porygon::contract::Fnv1a::new();
    code.write(include_bytes!("arena.rs"));
    let fp = format!("fp-8f541f80-{ms}ms-{cap}ns-{fingerprint}-{}", hex(&code.digest()));
    let a = agent.name();
    let manifest = Manifest::gen9ou("pikapro-teams:sets", format!("{a}/{fp}"));
    let id = hex(&manifest.hash());
    let mut receipt = format!("experimental-pairs-1\t{id}\t{a}\t{fp}\nseed\tA_as_p1\tA_as_p2\n");
    for seed in first..end {
        let teams = [source.generate(stream_seed(seed, Stream::Teams))?,
            source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?];
        receipt.push_str(&seed.to_string());
        for me in SideId::BOTH {
            let seats = Manifest::gen9ou("pikapro-teams:sets", format!("{a}/{fp}/{me:?}"));
            let score = game(teams.clone(), seed, me, agent.as_ref(), &mut peer, &seats, dir, cap)?;
            receipt.push('\t');
            receipt.push_str(score.as_str());
        }
        receipt.push('\n');
    }
    std::fs::write(dir.join("pairs.tmp"), receipt)?;
    std::fs::rename(dir.join("pairs.tmp"), dir.join("pairs.tsv"))?;
    Ok(())
}
