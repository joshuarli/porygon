#[path = "../../../crates/porygon/examples/arena/frozen.rs"]
mod frozen;
#[path = "../../../crates/porygon/examples/arena/simple.rs"]
mod simple;
#[path = "../../../crates/porygon/examples/packed/protocol.rs"]
mod packed;
#[path = "oracle/batch.rs"]
mod batch;
#[path = "oracle/coverage.rs"]
mod coverage;
#[path = "oracle/order.rs"]
mod order;
#[path = "oracle/random.rs"]
mod random;
#[path = "../src/interrupt.rs"]
mod interrupt;

use pikapro::{Battle, BattleEvent, BattleOptions, BattleRng, Choice, ChoiceError, Format, Progress,
    Request, Seed, SideId, SlotAction, legal::shown_actions};
use pikapro_conformance::{Replay, Scenario, check_replay_channels, compare, compare_requests, normalize,
    render_raw, renderer, scenario_json};
use pikapro_protocol::{Perspective, side_id};
use pikapro_view::{OwnMoves, OwnOverlay, Unavailable};
use porygon::{Manifest, Outcome, Shard, Teams, archive, contract::{Decision, Stream, match_id, stream_seed},
    shard::hex, teams::OPPONENT_MASK};
use std::{env, fmt::Write, fs, io::{BufRead, BufReader, Read}, path::Path};

type Result<T> = std::result::Result<T, String>;

const HELP: &str = "oracle emit ARCHIVE NEW_DIR | oracle check ARCHIVE DIR
  Export Gen 9 OU Sets records with explicit chance draws or check Showdown captures.
  Requires arena pairs.tsv and complete games. The oracle runs separately with oracle_draws.mjs.
  Ctrl-C discards uncommitted work after the current game (130), twice stops immediately.
  Example: oracle emit probes/search/evidence/v8-21k cases
  See docs/qualification.md for the pinned capture command.
oracle packed emit SEED P1_TEAM P2_TEAM COMMANDS
oracle packed check SEED P1_TEAM P2_TEAM COMMANDS TRACE
  Reconstruct both submitted Gen 9 OU teams and verify a packed command stream.
  Example: oracle packed emit 42 first.team second.team choices > match.json
oracle random PATH/TO/oracle.mjs BLOCK.tsv NEW_DIR
  Check one six-batch Random Battle block from the 36d08d8 search trial against Showdown.
  The oracle generates its own teams from the original seeds. Run random-match verify separately.
  Example: oracle random ./showdown-oracle/oracle.mjs 000.tsv receipts
oracle paired PATH/TO/oracle.mjs ARENA_ARCHIVE NEW_DIR
  Compare up to 4096 complete seat pairs in one pinned Node process.
  Save results.tsv after a complete pass and retain the first failing scenario and trace.
  Example: oracle paired ./showdown-oracle/oracle.mjs probes/search/evidence/v10-paced receipts
oracle interrupted PATH/TO/oracle.mjs INCOMPLETE_ARCHIVE REFERENCE_BLOCK FIRST FAILED_SEED FAILED_SEAT NEW_DIR
  Replay only the completed games before an interruption under the reference block's pair identity.
  Supply the challenger seat at the failure. Write prefix.tsv for mechanics checks only.
  Example: oracle interrupted ./showdown-oracle/oracle.mjs a044-fit a000-fit 1032193408 1032193430 P2 check
oracle order ARENA_ARCHIVE
  Offline only. Check both roles and report pre-turn Choice Scarf status for move-order audits.
  Example: oracle order a00-fit > order.tsv
oracle coverage HEURISTIC_ARCHIVE
  Replay the million-game Gen 9 OU corpus against all 245 recorded totals.
  Report registrations, observed move outcomes and explicit effect witnesses as TSV.
  Example: oracle coverage million/complete > effects.tsv
oracle batch PATH/TO/oracle.mjs HEURISTIC_ARCHIVE FIRST COUNT NEW_DIR
  Compare 1 to 8192 consecutive heuristic Sets games in one pinned Node process.
  Keep discrepancies, print a TSV summary and exit nonzero on any divergence.
  Example: oracle batch ./showdown-oracle/oracle.mjs games 593100800 128 receipts
oracle ice-face emit > case.json
oracle ice-face check TRACE > p1.channel
  Reproduce two Ice Face changes between player requests on the registered Sets teams.
oracle taunt emit > case.json
oracle taunt check TRACE > p2.channel
  Reproduce a U-turn replacement after three taunted moves and before Taunt ends.
oracle imprison emit > case.json
oracle imprison check TRACE
  Replay the hidden Struggle and Tera request from the mixed-team comparison.";

#[derive(Default)]
struct Triggers {
    order: Vec<order::Actor>,
    moves: usize,
    locked: usize,
    trapped: usize,
    maybe_trapped: usize,
    recharge: usize,
    reviving: usize,
    tera: usize,
    accepted: [usize; 2],
    refused: [usize; 2],
    requests: Vec<String>,
    switches: Vec<String>,
}

impl Triggers {
    fn observe(&mut self, battle: &Battle, seat: SideId, index: usize, request: u32) -> Result<()> {
        let own = OwnOverlay::from_request(&battle.request_data(seat));
        self.reviving += usize::from(own.mons.iter().any(|p| p.reviving));
        if let Some(active) = own.active[0] {
            self.order.push(order::Actor::snapshot(&own,seat,request,battle.format())?);
            self.moves += 1;
            self.tera += usize::from(active.can_terastallize.is_some());
            self.trapped += usize::from(active.trapped);
            self.maybe_trapped += usize::from(active.maybe_trapped);
            self.locked += usize::from(matches!(active.moves, OwnMoves::Locked(_)));
            self.recharge += usize::from(matches!(active.moves, OwnMoves::Recharge));
            if active.maybe_trapped {
                let mut accepted = 0;
                let mut refused = 0;
                for &action in shown_actions(battle, seat, &own.revealed()).slot(0) {
                    let SlotAction::Switch(slot) = action else { continue };
                    let result = match battle.clone().submit(seat, Choice::single(action)) {
                        Ok(_) => {
                            accepted += 1;
                            "accepted"
                        }
                        Err(ChoiceError::IllegalAction { slot: 0 }) => {
                            let mut update = own;
                            if !update.reject(battle, 0, Unavailable::Switch)
                                || update.active[0].is_none_or(|a| a.maybe_trapped || !a.trapped)
                                || shown_actions(battle, seat, &update.revealed()).slot(0).iter()
                                    .any(|a| matches!(a, SlotAction::Switch(_))) {
                                return Err(format!("switch refusal at choice {index} did not reveal the trap"));
                            }
                            refused += 1;
                            "trapped"
                        }
                        Err(e) => return Err(format!("unexpected switch response at choice {index}: {e:?}")),
                    };
                    self.switches.push(format!("|switchcheck|{index}|{}|{}|{result}", side_id(seat), slot+1));
                }
                self.accepted[seat.index()] += accepted;
                self.refused[seat.index()] += refused;
                self.requests.push(format!("{seat:?}:{request}:{accepted}:{refused}"));
            }
        }
        Ok(())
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
        Self::from_teams(teams,tape)
    }

    fn from_teams(teams: [pikapro::Team;2], tape: &Shard) -> Result<Self> {
        let seed = Seed::fast(stream_seed(tape.match_seed, Stream::Battle));
        let scenario = Scenario {
            format: Format::gen9_ou(), teams: teams.clone(), listed: Some(teams.clone()),
            seed: [0; 4], team_seeds: None,
            choices: tape.decisions.iter().map(|d| (d.side, d.choice.clone())).collect(),
            nicknames: [Vec::new(), Vec::new()], shiny: [Vec::new(), Vec::new()],
        };
        Self::recover(scenario,seed,&tape.decisions,tape.outcome,tape.turns)
    }

    fn recover(scenario: Scenario, seed: Seed, decisions: &[Decision], expected: Outcome, turns: u16) -> Result<Self> {
        let mut battle = Battle::new(scenario.format.clone(), scenario.teams.clone(), BattleOptions::new(seed).with_rng_trace())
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
        for (i,d) in decisions.iter().enumerate() {
            if d.request as usize != chunk_ends.len() || battle.request(d.side) == Request::Wait {
                return Err(format!("unexpected decision {}", d.request));
            }
            triggers.observe(&battle, d.side, i+1, d.request)?;
            let choice = porygon::engine::replay_choice(&battle,d.side,&d.choice)?;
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
        if outcome != expected || result.turns != turns { return Err("terminal drift".into()); }
        let words = words(seed, battle.events())?;
        Ok(Self { scenario, replay: Replay { battle, chunk_ends, requests: sent }, triggers, words })
    }

    fn json(&self) -> Result<String> {
        let mut text = scenario_json(&self.scenario, self.scenario.format.id);
        if text.pop() != Some('}') { return Err("bad scenario serialization".into()); }
        write!(text, ",\"draws\":{:?}}}", self.words).map_err(|e| e.to_string())?;
        Ok(text)
    }

    fn check(&self, path: &Path, rival: SideId) -> Result<String> {
        let meta = path.metadata().map_err(|e| format!("{path:?}: {e}"))?;
        if !meta.is_file() || meta.len() > 16*1024*1024 { return Err("invalid capture size or type".into()); }
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        self.row(&text,rival)
    }

    fn row(&self,text: &str,rival: SideId) -> Result<String> {
        let reveals = self.compare_trace(text)?;
        let t = &self.triggers;
        let requests = self.replay.requests.iter().map(Vec::len).sum::<usize>();
        let cases = if t.requests.is_empty() { "-".into() } else { t.requests.join(",") };
        Ok(format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{rival:?}\t{}\t{}\t{cases}", self.words.len(), requests,
            self.scenario.choices.len(), t.moves, t.trapped, t.maybe_trapped, t.locked, t.recharge,
            t.reviving, t.tera, reveals, t.accepted.iter().sum::<usize>(), t.refused.iter().sum::<usize>(),
            t.accepted[rival.index()], t.refused[rival.index()]))
    }

    fn compare_trace(&self, text: &str) -> Result<usize> {
        let mut theirs: Vec<_> = text.lines().map(str::to_owned).collect();
        let end = theirs.iter().position(|s| s.starts_with("|switchcheck|")).unwrap_or(theirs.len());
        if theirs[end..] != self.triggers.switches {
            return Err(format!("alternative switches: expected {:?}, observed {:?}", self.triggers.switches, &theirs[end..]));
        }
        theirs.truncate(end);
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
        Ok(ours.iter().filter(|line| line.starts_with("|replace|")).count())
    }
}

fn seats(input: &Path) -> Result<[Manifest; 2]> {
    let file = fs::File::open(input.join("pairs.tsv")).map_err(|e| format!("pairs.tsv: {e}"))?;
    let mut line = String::new();
    BufReader::new(file.take(4096)).read_line(&mut line).map_err(|e| e.to_string())?;
    let fields = line.trim_end().split('\t').collect::<Vec<_>>();
    let ["experimental-pairs-1", id, challenger, rival] = fields.as_slice() else {
        return Err("expected arena receipt".into());
    };
    porygon::shard::recorded_seats(&format!("{challenger}/{rival}"),id)
}

struct Interruption<'a> {
    reference: &'a Path,
    first: u64,
    failed: u64,
    seat: SideId,
}

enum Mode<'a> {
    Order(String),
    Emit,
    Check,
    Paired(batch::Oracle),
    Interrupted(batch::Oracle,Interruption<'a>),
}

#[derive(Default)]
struct Pairs(std::collections::BTreeMap<u64,[bool;2]>);

impl Pairs {
    fn record(&mut self,seed: u64,seat: SideId) -> Result<()> {
        let filled = &mut self.0.entry(seed).or_default()[seat.index()];
        if *filled { return Err(format!("duplicate seat {seed} {seat:?}")); }
        *filled = true;
        if self.0.len()>4096 { return Err("more than 4096 pairs".into()); }
        Ok(())
    }

    fn interrupted(&self, stop: &Interruption<'_>) -> Result<()> {
        let n=stop.failed.checked_sub(stop.first).ok_or("failure precedes first seed")?;
        if n>=4096 || self.0.is_empty() || self.0.len()!=n as usize+stop.seat.index() {
            return Err("wrong number of draws before interruption".into());
        }
        for seed in stop.first..stop.failed {
            if self.0.get(&seed)!=Some(&[true,true]) {
                return Err(format!("incomplete pair before interruption at {seed}"));
            }
        }
        if stop.seat==SideId::P2 && self.0.get(&stop.failed)!=Some(&[true,false]) {
            return Err("expected exactly the first seat of the interrupted pair".into());
        }
        Ok(())
    }

    fn complete(&self) -> Result<()> {
        if self.0.is_empty() || self.0.values().any(|seats| *seats!=[true,true]) {
            return Err("expected both seats on every draw".into());
        }
        Ok(())
    }
}

fn process(mut mode: Mode<'_>, input: &Path, directory: &Path) -> Result<u64> {
    let mut pairs = Pairs::default();
    let source = Teams::gen9ou_sets()?;
    let manifests = match &mode {
        Mode::Interrupted(_,stop) => {
            if input.join("pairs.tsv").try_exists().map_err(|e|e.to_string())? {
                return Err("interrupted archive already has a receipt".into());
            }
            seats(stop.reference)?
        }
        _ => seats(input)?,
    };
    let mut summary = String::from("seed\tmatch\tdraws\trequests\tchoices\tmoves\ttrapped\tmaybe_trapped\tlocked\trecharge\treviving\ttera\treplace\tswitch_accepted\tswitch_trapped\trival\trival_accepted\trival_trapped\tprobes\n");
    let n = archive::visit(input, |tape, _| {
        if interrupt::pending() { return Err("interrupted".into()); }
        let key = format!("{}-{}", tape.match_seed, tape.match_id);
        let challenger = SideId::BOTH.into_iter().find(|side| {
            let seat = &manifests[side.index()];
            tape.manifest_hash == seat.hash() && tape.match_id == match_id(seat, tape.match_seed, false)
        }).ok_or_else(|| format!("unrecognized arena seat {key}"))?;
        let game = Game::replay(&source, tape).map_err(|e| format!("{key}: {e}"))?;
        let row = match &mut mode {
            Mode::Emit => {
                return fs::write(directory.join(format!("{key}.json")),game.json()?).map_err(|e| format!("{key}: {e}"));
            }
            Mode::Order(out) => {
                pairs.record(tape.match_seed,challenger)?;
                return order::add(out,&game,tape.match_seed,challenger,&tape.decisions);
            }
            Mode::Check => game.check(&directory.join(format!("{key}.trace")),challenger.foe()),
            Mode::Paired(server) | Mode::Interrupted(server,_) => {
                pairs.record(tape.match_seed,challenger)?;
                server.paired(&game,challenger.foe(),directory,&key)
            }
        }.map_err(|e| format!("{key}: {e}"))?;
        writeln!(summary, "{}\t{}\t{row}", tape.match_seed, tape.match_id).map_err(|e| e.to_string())?;
        Ok(())
    })?;
    if interrupt::pending() { return Err("interrupted".into()); }
    if n == 0 { return Err("empty archive".into()); }
    match mode {
        Mode::Emit => {}
        Mode::Order(out) => {
            pairs.complete()?;
            print!("{out}");
        }
        Mode::Check => print!("{summary}"),
        Mode::Paired(server) => {
            server.finish().map_err(|e| e.to_string())?;
            pairs.complete()?;
            fs::write(directory.join("results.tsv"),summary).map_err(|e| e.to_string())?;
        }
        Mode::Interrupted(server,stop) => {
            server.finish().map_err(|e| e.to_string())?;
            pairs.interrupted(&stop)?;
            fs::write(directory.join("prefix.tsv"),summary).map_err(|e| e.to_string())?;
        }
    }
    Ok(n)
}

fn export(input: &Path, output: &Path) -> Result<u64> {
    if output.try_exists().map_err(|e| e.to_string())? { return Err(format!("{output:?} exists")); }
    let stage = output.with_file_name(format!(".oracle-{}.pending", std::process::id()));
    fs::create_dir(&stage).map_err(|e| format!("{stage:?}: {e}"))?;
    let result = process(Mode::Emit, input, &stage).and_then(|n| {
        fs::rename(&stage, output).map_err(|e| format!("{output:?}: {e}"))?;
        Ok(n)
    });
    if result.is_err() {
        fs::remove_dir_all(&stage).map_err(|e| format!("cleaning {stage:?}: {e}"))?;
    }
    result
}

const ICE_SEED: u64 = 465305825;

struct IceFace;

impl porygon::agent::Agent for IceFace {
    fn name(&self) -> &str { "ice-face-reproduction" }
    fn decide(&self, view: &pikapro_view::PlayerView<'_>, legal: &pikapro::LegalActions,
              rng: &mut BattleRng) -> Option<Choice> {
        let choice = match (legal.request(), view.me, view.public.turn) {
            (Request::TeamPreview { .. }, SideId::P1, _) => Choice::team(&[5,0,1,2,3,4]),
            (Request::TeamPreview { .. }, SideId::P2, _) => Choice::team(&[2,0,1,3,4,5]),
            (Request::Move, SideId::P1, 2 | 3) => Choice::single(SlotAction::Switch(5)),
            (Request::Move, _, 1..=3) => Choice::single(SlotAction::Move { index: 3, target: None, gimmick: None }),
            _ => return porygon::agents::Heuristic.decide(view, legal, rng),
        };
        legal.is_legal(&choice).then_some(choice)
    }
}

fn imprison() -> Result<Game> {
    use porygon::agent::Agent;
    let seed = 669386385;
    let sets = Teams::gen9ou_sets()?;
    let uniform = Teams::gen9ou_uniform()?;
    let team = |s| frozen::compose(&sets,&uniform,s)?.ok_or_else(|| "invalid hybrid".to_string());
    let teams = [team(seed)?,team(seed ^ OPPONENT_MASK)?];
    let epoch = frozen::epoch64()?;
    if epoch.name()!=frozen::FINAL { return Err("wrong epoch".into()); }
    let game = porygon::Runner::new([&simple::Simple,&epoch]).run(teams.clone(),seed,None)?;
    if !game.decisions.iter().any(|d| d.request==43 && d.side==SideId::P1 && d.choice=="move 2 terastallize") {
        return Err("missing Struggle case".into());
    }
    let manifest = Manifest::gen9ou("hybrid",format!("{}/{}",simple::Simple.name(),epoch.name()));
    let tape = Shard::new(&manifest,seed,false,game.outcome,game.turns,game.decisions);
    Game::from_teams(teams,&tape)
}

const TAUNT_SEED: u64 = 806093700;

struct TauntPivot;

impl porygon::agent::Agent for TauntPivot {
    fn name(&self) -> &str { "taunt-pivot-reproduction" }
    fn decide(&self, view: &pikapro_view::PlayerView<'_>, legal: &pikapro::LegalActions,
              rng: &mut BattleRng) -> Option<Choice> {
        let movement = |index| Choice::single(SlotAction::Move { index, target:None, gimmick:None });
        let choice = match (legal.request(), view.me, view.public.turn) {
            (Request::TeamPreview { .. },SideId::P1,_) => Choice::team(&[4,0,1,2,3,5]),
            (Request::TeamPreview { .. },SideId::P2,_) => Choice::team(&[5,0,1,2,3,4]),
            (Request::Move,SideId::P1,1..=3) | (Request::Move,SideId::P2,1) => movement(1),
            (Request::Move,SideId::P2,2) => Choice::single(SlotAction::Switch(2)),
            (Request::Move,SideId::P2,3) => movement(0),
            (Request::ForceSwitch { .. },SideId::P2,3) => Choice::single(SlotAction::Switch(1)),
            _ => return porygon::agents::Heuristic.decide(view,legal,rng),
        };
        legal.is_legal(&choice).then_some(choice)
    }
}

fn scripted(seed: u64, actor: &dyn porygon::agent::Agent) -> Result<Game> {
    let source = Teams::gen9ou_sets()?;
    let teams = [source.generate(stream_seed(seed, Stream::Teams))?,
        source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?];
    let game = porygon::play_verified(&porygon::Runner::new([actor;2]), teams, seed)?;
    let manifest = Manifest::gen9ou("pikapro-teams:sets", actor.name());
    Game::replay(&source, &Shard::new(&manifest, seed, false, game.outcome, game.turns, game.decisions))
}

fn prefix(game: &Game, seed: u64, side: SideId, limit: usize) -> Result<String> {
    let player = renderer(&game.scenario, Perspective::Player(side));
    let mut text = format!("game\t{seed}\t{side:?}\n");
    let tag = format!("|request|p{}|",side.index()+1);
    let mut choices = game.scenario.choices.iter().filter(|(s,_)| *s == side);
    for (i,(events,requests)) in game.replay.chunks().zip(&game.replay.requests).take(limit).enumerate() {
        for line in player.log(events) {
            if line.starts_with("|rng|") { continue; }
            text.push_str(&line);
            text.push('\n');
        }
        let json = requests.iter().find_map(|r| r.strip_prefix(&tag))
            .and_then(|r| r.strip_suffix('}')).ok_or("missing player request")?;
        let (_,action) = choices.next().ok_or("missing player choice")?;
        writeln!(text, "|request|{json},\"rqid\":{}}}\nchoice\t{action}", i+1).map_err(|e| e.to_string())?;
    }
    Ok(text)
}

fn submitted(seed: u64, left: &Path, right: &Path, commands: &Path) -> Result<Game> {
    let format = Format::gen9_ou();
    let load = |path| packed::Registration::packed(&packed::read(path,packed::TEAM_LIMIT)?,&format);
    let teams = [load(left)?,load(right)?];
    let script = packed::read(commands,packed::SCRIPT_LIMIT)?;
    let (record,public) = packed::replay(&teams,seed,&script)?;
    let scenario = Scenario {
        format, seed:[0;4], team_seeds:None,
        teams:teams.each_ref().map(|t| t.played.clone()),
        listed:Some(teams.each_ref().map(|t| t.sheet.team.clone())),
        choices:record.decisions.iter().map(|d| (d.side,d.choice.clone())).collect(),
        nicknames:teams.each_ref().map(|t| t.sheet.extras.iter().map(|x| x.name.clone()).collect()),
        shiny:teams.each_ref().map(|t| t.sheet.extras.iter().map(|x| x.shiny).collect()),
    };
    for side in SideId::BOTH {
        if scenario.listed_sheet(side)!=teams[side.index()].sheet {
            return Err("oracle cannot preserve all submitted team metadata".into());
        }
    }
    let seed = Seed::fast(stream_seed(seed,Stream::Battle));
    let game = Game::recover(scenario,seed,&record.decisions,record.outcome,record.turns)?;
    let view = renderer(&game.scenario,Perspective::Spectator);
    let mut lines = view.header();
    for chunk in game.replay.chunks() { lines.extend(view.log(chunk)); }
    let expected = lines.iter().filter(|s| !s.starts_with("|rng|")).map(String::as_str);
    if !expected.eq(public.lines()) { return Err("packed spectator replay drift".into()); }
    Ok(game)
}

fn usage() -> ! {
    eprintln!("{HELP}");
    std::process::exit(2)
}

fn main() -> Result<()> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    if args.iter().any(|x| x == "--help" || x == "-h") { println!("{HELP}"); return Ok(()); }
    if let [name,action,seed,left,right,commands,rest @ ..] = args.as_slice() && name=="packed" {
        let seed = seed.to_str().and_then(|s| s.parse().ok()).ok_or("invalid match seed")?;
        let game = submitted(seed,left.as_ref(),right.as_ref(),commands.as_ref())?;
        match rest {
            [] if action=="emit" => println!("{}",game.json()?),
            [trace] if action=="check" => println!("{}",game.check(trace.as_ref(),SideId::P1)?),
            _ => usage(),
        }
        return Ok(());
    }
    if matches!(args.as_slice(), [name,action] if name=="imprison" && action=="emit") {
        println!("{}",imprison()?.json()?);
        return Ok(());
    }
    if let [name,action,trace] = args.as_slice() && name=="imprison" && action=="check" {
        println!("{}",imprison()?.check(trace.as_ref(),SideId::P1)?);
        return Ok(());
    }
    if let [name,action,rest @ ..] = args.as_slice() && (name=="ice-face" || name=="taunt") {
        let (seed,agent,seat,n): (_, &dyn porygon::agent::Agent, _, _) = if name=="ice-face" {
            (ICE_SEED,&IceFace,SideId::P1,5)
        } else { (TAUNT_SEED,&TauntPivot,SideId::P2,6) };
        match rest {
            [] if action=="emit" => println!("{}",scripted(seed,agent)?.json()?),
            [trace] if action=="check" => {
                let game = scripted(seed,agent)?;
                eprintln!("{}", game.check(trace.as_ref(),seat)?);
                print!("{}",prefix(&game,seed,seat,n)?);
            }
            _ => usage(),
        }
        return Ok(());
    }
    if let [command,oracle,input,out] = args.as_slice() && command == "random" {
        interrupt::watch_signals().map_err(|e| e.to_string())?;
        return random::check(oracle.as_ref(),input.as_ref(),out.as_ref());
    }
    if let [command,oracle,input,rest @ ..] = args.as_slice() && (command=="paired" || command=="interrupted") {
        let (stop,out)=match rest {
            [out] if command=="paired" => (None,out),
            [reference,first,failed,seat,out] if command=="interrupted" => {
                let first=first.to_str().and_then(|s|s.parse().ok()).ok_or("invalid first seed")?;
                let failed=failed.to_str().and_then(|s|s.parse().ok()).ok_or("invalid failed seed")?;
                let seat=match seat.to_str() {
                    Some("P1") => SideId::P1,
                    Some("P2") => SideId::P2,
                    _ => return Err("expected failed challenger seat P1 or P2".into()),
                };
                (Some(Interruption {reference:reference.as_ref(),first,failed,seat}),out)
            }
            _ => usage(),
        };
        interrupt::watch_signals().map_err(|e| e.to_string())?;
        fs::create_dir(out).map_err(|e| format!("{out:?}: {e}"))?;
        let server = batch::Oracle::new(oracle.as_ref()).map_err(|e| e.to_string())?;
        let mode=match stop {
            Some(stop) => Mode::Interrupted(server,stop),
            None => Mode::Paired(server),
        };
        let result = process(mode,input.as_ref(),out.as_ref());
        interrupt::checkpoint();
        eprintln!("{} games",result?);
        return Ok(());
    }
    if let [command,input] = args.as_slice() && command == "order" {
        interrupt::watch_signals().map_err(|e|e.to_string())?;
        let result=process(Mode::Order(order::HEADER.to_owned()),input.as_ref(),input.as_ref());
        interrupt::checkpoint();
        eprintln!("{} games",result?);
        return Ok(());
    }
    if let [command,input] = args.as_slice() && command == "coverage" {
        interrupt::watch_signals().map_err(|e|e.to_string())?;
        let result = coverage::run(input.as_ref());
        interrupt::checkpoint();
        return result;
    }
    if let [command,oracle,input,first,count,out] = args.as_slice() && command == "batch" {
        interrupt::watch_signals().map_err(|e| e.to_string())?;
        let first = first.to_str().and_then(|n| n.parse::<u64>().ok()).ok_or("invalid first seed")?;
        let count = count.to_str().and_then(|n| n.parse::<u64>().ok()).ok_or("invalid game count")?;
        let result = batch::compare(oracle.as_ref(),input.as_ref(),first,count,out.as_ref());
        interrupt::checkpoint();
        return result;
    }
    let [command, input, output] = args.as_slice() else { usage() };
    interrupt::watch_signals().map_err(|e| e.to_string())?;
    let result = match command.to_str() {
        Some("emit") => export(input.as_ref(), output.as_ref()),
        Some("check") => process(Mode::Check, input.as_ref(), output.as_ref()),
        _ => usage(),
    };
    interrupt::checkpoint();
    eprintln!("{} games", result?);
    Ok(())
}

#[test]
fn ice_face_player_channel_excludes_chance_and_has_both_transitions() {
    let game = scripted(ICE_SEED,&IceFace).unwrap();
    let channel = prefix(&game,ICE_SEED,SideId::P1,5).unwrap();
    assert!(!channel.contains("|rng|"));
    let own = channel.lines().filter(|s| s.starts_with("|request|")).collect::<Vec<_>>();
    assert_eq!(own.len(), 5);
    assert!(own.iter().all(|s| s.contains("\"id\":\"p1\"")));
    let events = channel.split(own[3]).nth(1).unwrap().split(own[4]).next().unwrap();
    let changes = events.lines().filter(|s| s.starts_with("|detailschange|")).collect::<Vec<_>>();
    assert_eq!(changes, ["|detailschange|p1a: Eiscue|Eiscue, M", "|detailschange|p1a: Eiscue|Eiscue-Noice, M"]);
    assert!(own[4].contains("\"details\":\"Eiscue-Noice, M\""));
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

#[test]
fn probing_rejected_and_accepted_switches_keeps_the_recorded_game_intact() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("evidence/v8-21k");
    let source = Teams::gen9ou_sets().unwrap();
    let mut seen = [0, 0];
    archive::visit(&root, |tape, _| {
        if matches!(tape.match_seed, 396492872 | 399769632) {
            let t = Game::replay(&source, tape)?.triggers;
            match tape.match_seed {
                396492872 => {
                    seen[0] += t.refused[0];
                    assert_eq!(t.accepted, [0, 0]);
                }
                _ => {
                    seen[1] += t.accepted[1];
                    assert_eq!(t.refused, [0, 0]);
                }
            }
        }
        Ok(())
    }).unwrap();
    assert_eq!(seen, [8, 20]);
}

#[test]
fn hidden_struggle_preserves_tera_for_a_later_switch() {
    let game = imprison().unwrap();
    let lines = render_raw(&game.scenario,&game.replay);
    let struggles = lines.iter().enumerate().filter_map(|(i,line)|
        line.starts_with("|move|p1a: Squawkabilly|Struggle|").then_some(i)).collect::<Vec<_>>();
    let tera: Vec<_> = lines.iter().enumerate().filter(|(_,s)| s.starts_with("|-terastallize|p1a:")).collect();
    assert_eq!(struggles.len(),5);
    assert_eq!(tera.len(),1);
    assert!(tera[0].0>struggles[4]);
    assert_eq!(tera[0].1,"|-terastallize|p1a: Iron Moth|Fire");
    assert_eq!(game.words.len(),125);
}

#[test]
fn both_seats_are_required_once_per_arena_draw() {
    let mut pairs = Pairs::default();
    assert!(pairs.complete().is_err());
    pairs.record(17,SideId::P2).unwrap();
    assert!(pairs.record(17,SideId::P2).is_err());
    pairs.record(18,SideId::P1).unwrap();
    assert!(pairs.complete().is_err());
    pairs.record(17,SideId::P1).unwrap();
    pairs.record(18,SideId::P2).unwrap();
    pairs.complete().unwrap();
    for seed in 19..4113 { pairs.record(seed,SideId::P1).unwrap(); }
    assert!(pairs.record(4113,SideId::P1).is_err());
}

#[test]
fn the_third_taunted_move_can_precede_a_replacement_request() {
    let game = scripted(TAUNT_SEED,&TauntPivot).unwrap();
    let channel = prefix(&game,TAUNT_SEED,SideId::P2,6).unwrap();
    assert_eq!(channel.matches("|move|p1a: Vigoroth|Earthquake|").count(),3);
    let (_,turn) = channel.split_once("|turn|3\n").unwrap();
    let (pivot,next) = turn.split_once("choice\tswitch 2\n").unwrap();
    assert!(pivot.contains("|move|p2a: Corviknight|U-turn|"));
    assert!(pivot.contains("\"forceSwitch\":[true]"));
    assert!(!pivot.contains("|-end|p1a: Vigoroth|move: Taunt"));
    assert!(next.contains("|-end|p1a: Vigoroth|move: Taunt"));
    assert!(!channel.contains("|rng|"));
}

#[test]
fn registered_teams_replay_with_the_public_fixture_and_draw_stream() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/porygon/tests/fixtures/packed-v1");
    let game = submitted(42,&root.join("1.team"),&root.join("2.team"),&root.join("commands")).unwrap();
    assert_eq!(game.words.len(),69);
    assert_eq!(game.scenario.choices.len(),42);
    assert_eq!(game.replay.requests.iter().map(Vec::len).sum::<usize>(),48);
    assert_eq!(game.replay.battle.result().unwrap().winner,Some(SideId::P2));
    assert!(submitted(42,&root.join("2.team"),&root.join("1.team"),&root.join("commands")).is_err());
}

#[test]
fn interrupted_prefix_keeps_a_lone_first_seat_without_qualifying_a_pair() {
    let mut pairs=Pairs::default();
    let mut stop=Interruption {reference:Path::new("."),first:41,failed:42,seat:SideId::P1};
    assert!(pairs.interrupted(&stop).is_err());
    pairs.record(41,SideId::P1).unwrap();
    assert!(pairs.interrupted(&stop).is_err());
    pairs.record(41,SideId::P2).unwrap();
    pairs.interrupted(&stop).unwrap();
    let mut wrong=Pairs(pairs.0.clone());
    wrong.record(42,SideId::P2).unwrap();
    pairs.record(42,SideId::P1).unwrap();
    assert!(pairs.interrupted(&stop).is_err());
    stop.seat=SideId::P2;
    pairs.interrupted(&stop).unwrap();
    assert!(wrong.interrupted(&stop).is_err());
    assert!(pairs.complete().is_err());
    pairs.record(42,SideId::P2).unwrap();
    assert!(pairs.interrupted(&stop).is_err());
    pairs.complete().unwrap();
}

#[test]
fn interrupted_prefix_requires_exact_contiguous_seeds_before_failure() {
    let mut pairs=Pairs::default();
    let mut stop=Interruption {reference:Path::new("."),first:20,failed:22,seat:SideId::P1};
    for seed in [20,22] {
        for seat in SideId::BOTH { pairs.record(seed,seat).unwrap(); }
    }
    assert!(pairs.interrupted(&stop).is_err());
    stop.failed=19;
    assert!(pairs.interrupted(&stop).is_err());
    stop.failed=u64::MAX;
    assert!(pairs.interrupted(&stop).is_err());
    stop.first=22;
    stop.failed=22;
    stop.seat=SideId::P2;
    let mut one=Pairs::default();
    one.record(22,SideId::P1).unwrap();
    one.interrupted(&stop).unwrap();
}
