//! Offline paired arena. Foul Play receives only its own Showdown channel.
#[path = "arena/arbiter.rs"]
pub(crate) mod arbiter;
#[path = "arena/deadline.rs"]
pub(crate) mod deadline;
#[path = "arena/belief.rs"]
pub(crate) mod belief;
#[path = "arena/lead.rs"]
pub(crate) mod lead;
#[path = "arena/strata.rs"]
mod strata;
#[path = "arena/tree.rs"]
pub(crate) mod tree;
#[path = "arena/value.rs"]
mod value;

use belief::{Prior, Strategy};
use tree::{Method, Role};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use pikapro::{Battle, BattleOptions, Format, Request, Seed, SideId, Team};
use pikapro_protocol::{Perspective, Renderer, format_choice, parse_choice_for};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};
use porygon::{Manifest, Outcome, Runner, Search, Shard, Teams, agent::Agent, agents::{Heuristic, Random},
    contract::{Decision, Stream, rng_for, stream_seed}, engine::MAX_REQUESTS, kb::Model, shard::hex, teams::OPPONENT_MASK};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const LAYERS: [&str; 9] = ["v3", "v4", "v5", "v6", "v7", "v8", "v9", "v10", "v11"];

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
        let (script, greeting_prefix, prior) = match prior.split_once(':') {
            Some((ver, path)) if ver == "v2" || LAYERS.contains(&ver) =>
                (format!("tools/foul_play_{ver}.py"), "porygon-fp-2 ", path),
            _ => ("tools/foul_play_match.py".to_string(), "porygon-fp-1 ", prior),
        };
        let mut child = Command::new("python3").args([&script, prior, &ms.to_string()])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let output = BufReader::new(child.stdout.take().ok_or("missing pipe")?);
        let mut peer = Self { child, output };
        let greeting = peer.line()?;
        let fingerprint = greeting.strip_prefix(greeting_prefix).ok_or("wrong peer version")?;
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

#[path = "arena/simple.rs"]
pub(crate) mod simple;
use simple::Simple;

fn linear(text: &str) -> Result<porygon::policy::Policy> {
    let mut fields = text.split_whitespace();
    let name = fields.next().ok_or("missing policy identity")?;
    let mut weights = [0.; porygon::policy::DIM];
    for w in &mut weights {
        *w = fields.next().ok_or("missing coefficient")?.parse::<f64>()?;
        if !w.is_finite() || w.abs() > 16. { return Err("invalid coefficient".into()); }
    }
    let policy = porygon::policy::Policy::new(weights);
    if fields.next().is_some() || policy.name() != name { return Err("policy mismatch".into()); }
    Ok(policy)
}

fn reveal_refusal(battle: &Battle, own: &mut OwnOverlay, choice: pikapro::Choice) -> Result<()> {
    let pikapro::Choice::Actions(actions) = choice else { return Err("invalid preview".into()); };
    let refusal = match actions[0] {
        pikapro::SlotAction::Switch(_) => pikapro_view::Unavailable::Switch,
        pikapro::SlotAction::Move { index, .. } => pikapro_view::Unavailable::Move { index },
        pikapro::SlotAction::Pass => return Err("invalid pass".into()),
    };
    if !own.reject(battle, 0, refusal) { return Err("no new restriction".into()); }
    Ok(())
}

enum Rival {
    FoulPlay(Peer),
    Native(Box<dyn Agent>),
}

type CpuClock = fn() -> Option<Duration>;

fn charged_since(read: CpuClock, start: Duration) -> Result<Duration> {
    read().and_then(|now| now.checked_sub(start)).ok_or_else(|| "invalid process CPU clock".into())
}

#[test]
fn cpu_meter_rejects_missing_or_decreasing_time() {
    let start = Duration::from_nanos(12);
    assert!(charged_since(|| None, start).is_err());
    assert!(charged_since(|| Some(Duration::ZERO), start).is_err());
    assert_eq!(charged_since(|| Some(Duration::from_nanos(27)), start).unwrap().as_nanos(), 15);
}

struct Challenger<'a> {
    clock: Option<CpuClock>,
    cap: u64,
    baseline: Box<dyn Agent>,
    strategy: Option<(Prior, Method<'a>)>,
}

struct Deadlines {
    output: std::io::BufWriter<std::fs::File>,
    costs: [deadline::Costs;2],
}

impl Deadlines {
    fn start(dir: &Path) -> Result<Self> {
        let mut output=std::io::BufWriter::new(std::fs::File::create_new(dir.join("decisions.tmp"))?);
        writeln!(output,"{}",deadline::HEADER)?;
        Ok(Self { output,costs:[deadline::Costs::default();2] })
    }

    fn finish(mut self, dir: &Path) -> Result<()> {
        self.output.flush()?;
        let [a,b]=self.costs;
        eprintln!("challenger={a:?} rival={b:?} matched={} reliable={}",a.matched(&b),a.reliable() && b.reliable());
        std::fs::rename(dir.join("decisions.tmp"),dir.join("decisions.tsv"))?;
        Ok(())
    }
}

fn game(teams: [Team; 2], seed: u64, me: SideId, agent: &Challenger<'_>, peer: &mut Rival,
        manifest: &Manifest, dir: &Path, mut ledger: Option<&mut Deadlines>) -> Result<Outcome> {
    let mut timing=deadline::Game::default();
    let cap = agent.cap;
    let mut strategy = agent.strategy.as_ref().map(|(prior, method)|
        Strategy::new(teams[me.index()].clone(), prior, *method));
    let mut rival_rng = rng_for(seed, if me == SideId::P1 { Stream::AgentP2 } else { Stream::AgentP1 });
    let mut battle = Battle::new(Format::gen9_ou(), teams.clone(),
        BattleOptions::new(Seed::fast(stream_seed(seed, Stream::Battle))))?;
    let mut tracker = PublicTracker::for_format(battle.format());
    let renderer = Renderer::new(battle.format(), Perspective::Player(me.foe()));
    let mut rng = rng_for(seed, if me == SideId::P1 { Stream::AgentP1 } else { Stream::AgentP2 });
    let our_channel = Renderer::new(battle.format(), Perspective::Player(me));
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
            if let Some(book)=ledger {
                let official=timing.adjudicate(replay.outcome)?;
                for (i,side) in [me,me.foe()].into_iter().enumerate() {
                    book.costs[i].add(timing.costs[side.index()]);
                }
                eprintln!("deadlines {seed} {me:?} {official:?} first={:?}",timing.first);
            }
            Shard::new(manifest, seed, false, replay.outcome, replay.turns, tape).write_atomic(dir)?;
            if let Some(s) = strategy {
                if let Some(loss) = s.first_loss { loss.report(seed, me); }
                eprintln!("{:?}", s.counts);
            }
            eprintln!("{seed} {me:?} {:?} {} turns native_wall_us={} rival_us={}",
                replay.outcome, replay.turns, elapsed.as_micros(), cpu / 1000);
            return Ok(replay.outcome);
        }
        if request > MAX_REQUESTS { break; }
        if matches!(peer, Rival::FoulPlay(_)) { lines.extend(renderer.log(battle.events())); }
        let observation = strategy.as_ref().map(|_| our_channel.log(battle.events()));
        for event in battle.drain_events() { tracker.apply(&event); }
        let pending = SideId::BOTH.map(|s| battle.request(s) != Request::Wait);
        let planned = if let (Some(s), Some(log)) = (&mut strategy, observation) {
            let mut own = OwnOverlay::from_request(&battle.request_data(me));
            let shown = pikapro::legal::shown_actions(&battle, me, &own.revealed());
            let start = Instant::now();
            let meter = match agent.clock {
                Some(read) => Some((read, read().ok_or("missing process CPU clock")?)),
                None => None,
            };
            let mut planned = s.step(&PlayerView::new(me, &tracker, &own), log, &shown, &mut rng);
            while let Some(c) = planned {
                let offered = pikapro::legal::shown_actions(&battle, me, &own.revealed());
                if !offered.is_legal(&c) { return Err("invalid strategy choice".into()); }
                if battle.legal_actions(me).is_legal(&c) { break; }
                reveal_refusal(&battle, &mut own, c)?;
                eprintln!("retry strategy {seed} {me:?} request {request} {c:?}");
                let updated = pikapro::legal::shown_actions(&battle, me, &own.revealed());
                planned = s.retry(&PlayerView::new(me, &tracker, &own), &updated, &mut rng);
            }
            let cost = start.elapsed();
            if let Some((read, began)) = meter {
                eprintln!("strategy_cpu_ns {}", charged_since(read, began)?.as_nanos());
            }
            if cap != 0 && cost.as_nanos() > cap as u128 { return Err("strategy exceeded cap".into()); }
            elapsed += cost;
            planned
        } else { None };
        for side in SideId::BOTH.into_iter().filter(|s| pending[s.index()]) {
            let data = battle.request_data(side);
            let own = OwnOverlay::from_request(&data);
            let shown = pikapro::legal::shown_actions(&battle, side, &own.revealed());
            let mut charged=None;
            let choice = if side == me && strategy.is_some() {
                planned.ok_or("strategy returned no choice")?
            } else if let Rival::FoulPlay(peer) = peer && side != me {
                let (raw, nanos) = peer.ask(&lines, &renderer.request_json(&data), request)
                    .map_err(|e| format!("request {request} {side:?}: {e}"))?;
                lines.clear();
                if cap != 0 && nanos > cap {
                    return Err(format!("request {request} {side:?}: Foul Play decision exceeded CPU ceiling ({nanos}ns)").into());
                }
                cpu = cpu.checked_add(nanos).ok_or("CPU overflow")?;
                charged=Some(nanos);
                parse_choice_for(&battle, side, &raw, &[]).map_err(|e| format!("rejected {raw}: {e:?}"))?
            } else {
                let (policy, random) = match &*peer {
                    Rival::Native(rival) if side != me => (rival.as_ref(), &mut rival_rng),
                    _ => (agent.baseline.as_ref(), &mut rng),
                };
                let meter=if ledger.is_some() {
                    let read=agent.clock.ok_or("missing contest meter")?;
                    Some((read,read().ok_or("missing process CPU clock")?))
                } else { None };
                let start = Instant::now();
                let mut updated = own;
                let c = loop {
                    let offered = pikapro::legal::shown_actions(&battle, side, &updated.revealed());
                    let choice = policy.decide(&PlayerView::new(side, &tracker, &updated), &offered, random)
                        .ok_or("no native choice")?;
                    if !offered.is_legal(&choice) { return Err("invalid native choice".into()); }
                    if battle.legal_actions(side).is_legal(&choice) { break choice; }
                    reveal_refusal(&battle, &mut updated, choice)?;
                    eprintln!("retry {seed} {side:?} request {request} {choice:?}");
                };
                let cost = start.elapsed();
                if let Some((read,began))=meter {
                    charged=Some(charged_since(read,began)?.as_nanos().try_into()?);
                }
                if cap != 0 && cost.as_nanos() > cap as u128 {
                    return Err(format!("request {request} {side:?}: native exceeded cap ({}ns wall)", cost.as_nanos()).into());
                }
                if side == me { elapsed += cost; } else { cpu += cost.as_nanos() as u64; }
                c
            };
            if !shown.is_legal(&choice) { return Err("choice outside visible request".into()); }
            battle.submit(side, choice).map_err(|e|
                format!("request {request} {side:?} {choice:?} submission failed {e:?}"))?;
            if let Some(book)=&mut ledger {
                let ns=charged.ok_or("missing decision time")?;
                timing.record(request,side,ns)?;
                writeln!(book.output,"{seed}\t{me:?}\t{request}\t{side:?}\t{ns}")?;
            }
            tape.push(Decision { request, side, choice: format_choice(&choice, 1) });
        }
    }
    Err("request cap".into())
}

const USAGE: &str = "arena fit MODEL DIR...
arena POLICY OPPONENT SAMPLE_MS CAP_MS FIRST PAIRS OUT

POLICY is random, heuristic, lead:FILE, exchange:FILE, student:FILE, arbiter:FILE, preference:FILE, hybrid:FILE, opponent:FILE, linear:FILE, search, knowledge:FILE, guided, mixed, uct, value:FILE
guided-rescue, guided-refresh, guided-reuse, guided-seeds, guided-strata, or guided-{order,prior,rollout,opponent,fallback,combined}
using frozen epoch 64 for the six learned roles.
OPPONENT is simple, heuristic, search, a Foul Play prior directory (v1), v2:DIR, v3:DIR, v4:DIR, v5:DIR, v6:DIR, v7:DIR, v8:DIR, v9:DIR, v10:DIR or v11:DIR.
V8 through V11 require the release hit_rolls example from probes/search. Example: arena heuristic v10:prior 5 250 484966400 2 trial
Use 1..1000 ms per Foul Play sample (ignored for native opponents).
A zero decision cap disables the comparison ceiling. PAIRS must be 1..10000.
Guarded search with v11 accepts adjudicate in place of CAP_MS for symmetric process CPU deadlines.
Example: PORYGON_SEARCH=guarded-fitted-replies:5 porygon-search projection v11:prior 5 adjudicate 42 2 trial
Use a fresh OUT. Only a complete run publishes pairs.tsv.
Interrupts stop the run. Keep incomplete tapes separate and repeat in a fresh directory.";

fn publish_model(inputs: &[String], destination: &Path) -> Result<()> {
    let mut name = destination.as_os_str().to_owned();
    name.push(format!(".{}.training", std::process::id()));
    let dir = Path::new(&name);
    std::fs::create_dir(dir)?;
    let temp = dir.join("model");
    let result = value::fit(inputs, &temp).map_err(Into::into).and_then(|()| -> Result<()> {
        std::fs::hard_link(&temp, destination)?;
        Ok(())
    });
    if let Err(e) = std::fs::remove_file(&temp) && e.kind() != std::io::ErrorKind::NotFound {
        return Err(e.into());
    }
    std::fs::remove_dir(dir)?;
    result
}

pub fn main() -> Result<()> {
    run(None, None)
}

pub fn run(extra: Option<Box<dyn Agent>>, clock: Option<CpuClock>) -> Result<()> {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    let identify = args.first().is_some_and(|s| s == "identify");
    if identify { args.remove(0); }
    if args == ["--help"] {
        println!("{USAGE}");
        return Ok(());
    }
    if let [cmd, model, inputs @ ..] = args.as_slice() && cmd == "fit" && !inputs.is_empty() {
        return publish_model(inputs, Path::new(model));
    }
    let [policy, prior, budget, ceiling, first, count, out] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let adjudicate=ceiling=="adjudicate";
    let clock=if extra.is_some() && !adjudicate { None } else { clock };
    let cap=if adjudicate {
        if policy!="projection" || clock.is_none() || !prior.starts_with("v11:") {
            return Err("adjudication requires a metered projection and v11".into());
        }
        0
    } else { ceiling.parse::<u64>()?.checked_mul(1_000_000).ok_or("CPU cap overflow")? };
    let learned = policy.strip_prefix("value:").map(|path| -> Result<_> {
        let (net, id) = value::Net::decode(&std::fs::read(path)?)?;
        Ok((net, format!("guided-value-{id}")))
    }).transpose()?;
    let search_model = policy.split_once(':').filter(|(role, _)| matches!(*role, "hybrid" | "opponent"))
        .map(|(role, path)| -> Result<_> {
        let model = porygon::student::Student::decode(&std::fs::read_to_string(path)?)?;
        let id = format!("reuse-{role}-{}", model.name());
        Ok((model, id))
    }).transpose()?;
    let method = match policy.as_str() {
        name if name.starts_with("hybrid:") => search_model.as_ref().map(|(net, _)| Method::Hybrid(net)),
        name if name.starts_with("opponent:") => search_model.as_ref().map(|(net, _)| Method::Opponent(net)),
        name if name.starts_with("value:") => learned.as_ref().map(|(net, _)| Method::Learned(net)),
        "guided" => Some(Method::Guided),
        "guided-rescue" => Some(Method::Rescue),
        "guided-refresh" => Some(Method::Refresh),
        "guided-reuse" => Some(Method::Reuse),
        "guided-seeds" => Some(Method::Seeds),
        "guided-strata" => Some(Method::Strata),
        "guided-order" => Some(Method::Epoch(Role::Order)),
        "guided-prior" => Some(Method::Epoch(Role::Prior)),
        "guided-rollout" => Some(Method::Epoch(Role::Rollout)),
        "guided-opponent" => Some(Method::Epoch(Role::Opponent)),
        "guided-fallback" => Some(Method::Epoch(Role::Fallback)),
        "guided-combined" => Some(Method::Epoch(Role::Combined)),
        "mixed" => Some(Method::Mixed),
        "uct" => Some(Method::Uct),
        _ => None,
    };
    let epoch = matches!(method, Some(Method::Epoch(_)))
        .then(|| format!("{policy}-{}", tree::EPOCH.name()));
    let baseline: Box<dyn Agent> = match policy.as_str() {
        "projection" => extra.ok_or("projection requires the standalone search probe")?,
        _ if method.is_some() => Box::new(Heuristic),
        name if name.starts_with("lead:") => Box::new(lead::Lead::decode(&std::fs::read_to_string(&name[5..])?)?),
        name if name.starts_with("exchange:") => Box::new(porygon::exchange::Exchange::decode(&std::fs::read_to_string(&name[9..])?)?),
        name if name.starts_with("student:") => Box::new(porygon::student::Student::decode(&std::fs::read_to_string(&name[8..])?)?),
        name if name.starts_with("arbiter:") => Box::new(arbiter::Arbiter::decode(&std::fs::read_to_string(&name[8..])?, false)?),
        name if name.starts_with("preference:") => Box::new(arbiter::Arbiter::decode(&std::fs::read_to_string(&name[11..])?, true)?),
        name if name.starts_with("linear:") => Box::new(linear(&std::fs::read_to_string(&name[7..])?)?),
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
    let strategy = method.map(|m| Prior::generate(&source).map(|mut pool| {
        if m == Method::Strata { pool.group(); }
        (pool, m)
    })).transpose()?;
    if clock.is_some() && strategy.is_none() && !adjudicate { return Err("expected a metered strategy".into()); }
    let agent = Challenger { clock, baseline, strategy, cap };
    let (mut peer, opponent) = match prior.as_str() {
        "simple" => (Rival::Native(Box::new(Simple)), Simple.name().to_owned()),
        "heuristic" => (Rival::Native(Box::new(Heuristic)), Heuristic.name().to_owned()),
        "search" => (Rival::Native(Box::new(Search::default())), Search::default().name().to_owned()),
        _ => {
            let (process, fingerprint) = Peer::start(prior, ms)?;
            let version = if let Some((ver, _)) = prior.split_once(':').filter(|(v, _)| LAYERS.contains(v)) {
                let mut source = porygon::contract::Fnv1a::new();
                for layer in LAYERS {
                    source.write(&std::fs::read(format!("tools/foul_play_{layer}.py"))?);
                    if layer == "v8" {
                        let suffix = std::env::consts::DLL_SUFFIX;
                        source.write(&std::fs::read(format!("target/search/release/examples/libhit_rolls{suffix}"))?);
                    }
                    if layer == ver { break; }
                }
                format!("fp-{ver}-{}", hex(&source.digest()))
            } else if prior.starts_with("v2:") { "fp-v2".into() } else { "fp".into() };
            (Rival::FoulPlay(process), format!("{version}-8f541f80-revive-first-{ms}ms-{fingerprint}"))
        }
    };
    let mut code = porygon::contract::Fnv1a::new();
    code.write(include_bytes!("arena.rs"));
    if adjudicate { code.write(include_bytes!("arena/deadline.rs")); }
    else if clock.is_some() { code.write(b"strategy-process-cpu-1"); }
    code.write(include_bytes!("arena/belief.rs"));
    code.write(include_bytes!("arena/strata.rs"));
    code.write(include_bytes!("arena/simple.rs"));
    code.write(include_bytes!("arena/tree.rs"));
    code.write(include_bytes!("arena/value.rs"));
    let limit=if adjudicate { deadline::TAG.to_owned() } else { format!("{cap}ns") };
    let rival_id = format!("{opponent}-{limit}-{}", hex(&code.digest()));
    let a = match &learned {
        Some((_, name)) => name.as_str(),
        None if method.is_some() => search_model.as_ref().map(|(_, id)| id.as_str())
            .or(epoch.as_deref()).unwrap_or(policy.as_str()),
        None => agent.baseline.name(),
    };
    let manifest = Manifest::gen9ou("pikapro-teams:sets", format!("{a}/{rival_id}"));
    let id = hex(&manifest.hash());
    if identify {
        println!("{id}");
        return Ok(());
    }
    std::fs::create_dir(dir)?;
    let mut ledger=adjudicate.then(||Deadlines::start(dir)).transpose()?;
    let mut receipt = format!("experimental-pairs-1\t{id}\t{a}\t{rival_id}\nseed\tA_as_p1\tA_as_p2\n");
    for seed in first..end {
        let teams = [source.generate(stream_seed(seed, Stream::Teams))?,
            source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?];
        receipt.push_str(&seed.to_string());
        for me in SideId::BOTH {
            let seats = Manifest::gen9ou("pikapro-teams:sets", format!("{a}/{rival_id}/{me:?}"));
            let score = game(teams.clone(), seed, me, &agent, &mut peer, &seats, dir, ledger.as_mut())
                .map_err(|error| format!("seed {seed}, challenger {me:?}: {error}"))?;
            receipt.push('\t');
            receipt.push_str(score.as_str());
        }
        receipt.push('\n');
    }
    if let Some(book)=ledger { book.finish(dir)?; }
    std::fs::write(dir.join("pairs.tmp"), receipt)?;
    std::fs::rename(dir.join("pairs.tmp"), dir.join("pairs.tsv"))?;
    Ok(())
}
