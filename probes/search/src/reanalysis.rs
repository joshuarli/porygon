use super::{Action, BattleRng, Choice, LegalActions, Policy, Projection, Request, Teams, arena, continuations, map};
use arena::{belief::{Prior, Strategy}, tree::Method};
use pikapro::SideId;
use poke_engine::mcts::MctsResult;
use porygon::{Manifest, Shard, archive, contract::{Stream, match_id, rng_for}, shard::hex};
use std::{collections::BTreeMap, fmt::Write, path::Path, sync::atomic::{AtomicI32, Ordering}};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub(super) struct Dataset {
    pub directory: &'static str,
    pub windows: [u64; 2],
    pub manifest: &'static str,
}

pub(super) const CONTROL: Dataset = Dataset {
    directory: "v7-22k",
    windows: [360448000, 363724800],
    manifest: "e6e5b4b282a7d0e2c092b23a2cfed1ff28f149c4a5e449618a30bb431dbc57af",
};
pub const COMMAND: &str = "reanalyze";
pub const HELP: &str = "porygon-search reanalyze FIRST PAIRS
  Replay Visits22k from probes/search/evidence/v7-22k and emit one TSV row per game.
  FIRST starts a contiguous range of PAIRS (1..128) inside one 128-pair window
  at 360448000 or 363724800. Uses Visits for both sides including the first reply.
  Ctrl-C discards the in-memory block after the current decision (130), twice stops immediately.
  Example: porygon-search reanalyze 360448000 2 > labels.tsv";

static STOP: AtomicI32 = AtomicI32::new(0);

extern "C" fn stop(signal: i32) {
    if STOP.swap(signal, Ordering::Relaxed) != 0 {
        reraise(signal);
    }
}

fn reraise(signal: i32) {
    // SAFETY: the installed terminal signal is valid. Both operations are async-signal-safe.
    unsafe {
        libc::signal(signal, libc::SIG_DFL);
        libc::raise(signal);
    }
}

pub(super) fn watch_signals() -> Result<()> {
    for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT] {
        // SAFETY: only single-threaded offline analysis commands own these process-wide handlers.
        if unsafe { libc::signal(sig, stop as *const () as libc::sighandler_t) } == libc::SIG_ERR {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(())
}

pub fn checkpoint() {
    let signal = STOP.load(Ordering::Relaxed);
    if signal != 0 {
        eprintln!("interrupted, discarded incomplete block");
        reraise(signal);
    }
}

pub fn range(args: &[String]) -> Option<std::ops::Range<u64>> {
    let [first, count] = args else { return None };
    let start = first.parse::<u64>().ok()?;
    let n = count.parse::<u64>().ok()?;
    let end = start.checked_add(n)?;
    (n > 0 && CONTROL.windows.iter().any(|&w| start >= w && end <= w + 128)).then_some(start..end)
}

pub(super) fn games(dataset: &Dataset, selected: std::ops::Range<u64>) -> Result<Vec<(SideId, Shard)>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("evidence").join(dataset.directory);
    let receipt = std::fs::read_to_string(root.join("pairs.tsv"))?;
    let mut lines = receipt.lines();
    let header: Vec<_> = lines.next().ok_or("empty receipt")?.split('\t').collect();
    let ["experimental-pairs-1", hash, policy, rival] = header.as_slice() else {
        return Err("expected frozen projection receipt".into());
    };
    let manifest = |label| Manifest::gen9ou("pikapro-teams:sets", label);
    if *hash != dataset.manifest || hex(&manifest(format!("{policy}/{rival}")).hash()) != dataset.manifest
        || lines.next() != Some("seed\tA_as_p1\tA_as_p2") { return Err("bad source manifest".into()); }
    let seats = SideId::BOTH.map(|me| manifest(format!("{policy}/{rival}/{me:?}")));
    let mut tapes = BTreeMap::new();
    archive::visit(&root, |shard, _| {
        if selected.contains(&shard.match_seed) { tapes.insert(shard.match_id, shard.clone()); }
        Ok(())
    })?;
    let mut output = Vec::new();
    for seed in dataset.windows.into_iter().flat_map(|w| w..w+128) {
        let mut row = lines.next().ok_or("short receipt")?.split('\t');
        if row.next() != Some(&seed.to_string()) { return Err("unexpected seed".into()); }
        if !selected.contains(&seed) { continue; }
        for me in SideId::BOTH {
            let id = match_id(&seats[me.index()], seed, false);
            let tape = tapes.remove(&id).ok_or("missing game")?;
            if tape.match_seed != seed || tape.swapped || row.next() != Some(tape.outcome.as_str()) {
                return Err("mismatched result".into());
            }
            output.push((me, tape));
        }
        if row.next().is_some() { return Err("extra seat".into()); }
    }
    if lines.next().is_some() || !tapes.is_empty() { return Err("extra data".into()); }
    Ok(output)
}

#[derive(Default)]
struct Trace(Vec<Vec<(Action, u32, f32)>>);

impl Trace {
    fn record(&mut self, result: &MctsResult) {
        self.0.push(result.s1.iter().map(|m| (m.move_choice, m.visits, m.total_score)).collect());
    }

    fn samples(&self, shown: &LegalActions, choice: Choice) -> Result<String> {
        let mut out = String::new();
        for row in &self.0 {
            let (_, visits, score) = row.iter().find(|x| map(x.0, shown) == Some(choice))
                .ok_or("inconsistent search menu")?;
            if *visits == 0 || !score.is_finite() { return Err("invalid search return".into()); }
            if !out.is_empty() { out.push(','); }
            write!(out, "{visits}:{score}")?;
        }
        Ok(out)
    }
}

fn game(source: &Teams, prior: &Prior, engine: &Projection, tape: &Shard, me: SideId) -> Result<String> {
    let seed = tape.match_seed;
    let teams = continuations::matchup(source, seed)?;
    let stream = if me == SideId::P1 { Stream::AgentP1 } else { Stream::AgentP2 };
    let random = |domain: u64| -> BattleRng { rng_for(seed ^ (domain << 60), stream) };
    let mut filters = [1, 2].map(|i| (Strategy::new(teams[me.index()].clone(), prior, Method::Reuse), random(i)));
    let mut draw = random(3);
    let mut entry = None;
    continuations::replay(teams, tape, me, |request, view, shown, lines, played| {
        checkpoint();
        if entry.is_some() { return Ok(()); }
        for (filter, rng) in &mut filters { filter.condition(view, lines.clone(), shown, rng); }
        let Some(played) = played else { return Ok(()) };
        let [a,b] = filters.each_mut().map(|(f,_)| f.record(played).expect("frame just observed"));
        if !matches!(shown.request(), Request::Move) || shown.slot(0).len() < 2 || a.is_empty() || b.is_empty() {
            return Ok(());
        }
        let mut trace = Trace::default();
        let Some(scores) = engine.rank_observed(view, shown, &mut draw, |m| trace.record(m)) else { return Ok(()) };
        let Some(mask) = continuations::shortlist(&scores, shown) else { return Ok(()) };
        if a.iter().chain(b).any(|p| mask.slot(0).iter().any(|&x| !p.battle.legal_actions(me).is_legal(&Choice::single(x)))) {
            return Ok(());
        }
        let mut row = format!("{request}\t{}\t{}\t{}", view.turn(), a.len(), b.len());
        for &action in mask.slot(0) {
            let index = shown.slot(0).iter().position(|&x| x == action).ok_or("unlisted candidate")?;
            write!(row, "\t{index}\t{}", trace.samples(shown, Choice::single(action))?)?;
        }
        for (pool, domain) in [(a,4), (b,5)] {
            let trials = continuations::trials(pool, me, &mask, random(domain), engine, engine)
                .ok_or("incomplete Visits trial")?;
            write!(row, "\t{trials}")?;
        }
        entry = Some(row);
        Ok(())
    })?;
    Ok(format!("{seed}\t{me:?}\t{}\t{}", tape.match_id, entry.as_deref().unwrap_or("0\t0\t0\t0\t-\t-\t-\t-\t-\t-")))
}

pub fn run(selected: std::ops::Range<u64>) -> Result<()> {
    watch_signals()?;
    let source = Teams::gen9ou_sets()?;
    let prior = Prior::generate(&source)?;
    let engine = Projection::new(Policy::Visits22k)?;
    let mut block = String::from("seed\tseat\tmatch\trequest\tturn\tpool_a\tpool_b\tleader\tleader_samples\trunner\trunner_samples\ttrials_a\ttrials_b\n");
    for (side, tape) in games(&CONTROL, selected)? {
        checkpoint();
        let row = game(&source, &prior, &engine, &tape, side)?;
        writeln!(block, "{row}")?;
        eprintln!("replayed {} {side:?}", tape.match_seed);
    }
    checkpoint();
    print!("{block}");
    Ok(())
}

#[test]
fn windows_are_disjoint_and_require_both_seats() {
    for args in [["360448000","0"], ["363724927","2"], ["360448128","1"], ["360448000","18446744073709551615"]] {
        assert!(range(&args.map(String::from)).is_none());
    }
    let samples = games(&CONTROL, range(&["360448000","2"].map(String::from)).unwrap()).unwrap();
    assert_eq!(samples.len(), 4);
    for (i, (side, tape)) in samples.iter().enumerate() {
        assert_eq!(*side, SideId::BOTH[i%2]);
        assert_eq!(tape.match_seed, CONTROL.windows[0] + i as u64/2);
    }
}
