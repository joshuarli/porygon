use super::{Agent, BattleRng, Choice, Fnv1a, LegalActions, PlayerView, Policy, Projection,
    Request, Teams, continuations, hex, interrupt, map, read_clock};
use pikapro::SideId;
use pikapro_protocol::format_choice;
use poke_engine::mcts::MctsResult;
use porygon::{Manifest, Runner, Shard, engine::RecordedBattle, play_verified};
use std::{fmt::Write, io::Write as _, ops::Range, sync::Mutex};

mod fit;
#[cfg(porygon_leaf)]
mod branches;
#[cfg(porygon_leaf)]
mod choices;
#[cfg(porygon_leaf)]
use crate::arena::deadline;
#[cfg(porygon_leaf)]
mod generation;
#[cfg(porygon_leaf)]
pub(super) mod replies;
#[cfg(porygon_leaf)]
mod series;
pub(super) mod value;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TEACHER: Policy = Policy::PacedVisits(11);
const SMOKE: Range<u64> = 442368000..442368004;
const TRAIN: Range<u64> = 445644800..445646848;
const TEST: Range<u64> = 448921600..448922112;

pub const HELP: &str = "porygon-search distill collect FIRST COUNT
  Collect 1..32 consecutive Paced Visits self-play games as a checked block on stdout.
  Ranges start at 442368000 (4 smoke), 445644800 (2048 fit) and 448921600 (512 test).
  Example: porygon-search distill collect 442368000 4 > smoke.tsv
porygon-search distill fit TRAIN.tsv TEST.tsv NEW_DIR
  Replay complete ranges in seed order. Write hard and soft models, held-out scores and costs.
  Ctrl-C stops at a decision boundary. Rerun the interrupted block before combining.
porygon-search distill value TRAIN.tsv TEST.tsv NEW_DIR
  Fit terminal win probabilities to the archived Paced Visits self-play traces from 1ccbe77.
  Compare with donor scores using the same projections and one paired observation per game.
  Example: porygon-search distill value train.tsv test.tsv probabilities
porygon-search distill transfer NEW_DIR
  Replay both v10 windows. Score the frozen outcome model on Visits requests, by seed pair.
porygon-search distill replies TRAIN.tsv TEST.tsv NEW_DIR
  In a staged donor build, predict replies in Paced Visits and v10 games from public views.
  Example: porygon-search distill replies train.tsv test.tsv replies
porygon-search distill series play smoke|calibration|confirmation|a|b BLOCK
  Pit the frozen reply filter against Paced Visits in both seats in the staged build.
  Example: porygon-search distill series play smoke 0 > smoke-00.tsv
porygon-search distill series verify smoke|calibration|confirmation|trial DIRECTORY
  Replay all selected blocks, check both search schedules and compare actual process CPU.
  Example: porygon-search distill series verify smoke traces
porygon-search distill series tune play smoke|train MASK BLOCK
  Test four reply priorities against the guarded parent, both seats. MASK is 0..15.
  Example: porygon-search distill series tune play train 3 0 > panels/03/train-00.tsv
porygon-search distill series tune verify ROOT
  Check all 16 smoke blocks, with one two-digit subdirectory per mask.
porygon-search distill series tune fit ROOT NEW_DIR
  Replay every training game. Require reliability and matching CPU before publishing the score update.
  Example: porygon-search distill series tune fit panels learned
porygon-search distill series allocate play POLICY BATCHES STAGE BLOCK
  Play one block vs guarded-fitted-replies:6. Stages are smoke, calibration, confirmation, selection, a, b.
  Example: porygon-search distill series allocate play focus-replies 6 smoke 0 > smoke-00.tsv
porygon-search distill series allocate verify POLICY BATCHES STAGE DIRECTORY
  Check one allocation policy and stage, accounting for deadlines on both sides.
  Example: porygon-search distill series allocate verify focus-replies 6 smoke panels/focus-replies
porygon-search distill series allocate select|qualify ROOT
  Select on training wins and check both holdouts for that player only. Use one subdirectory per policy.
  Example: porygon-search distill series allocate select panels
porygon-search distill series allocate direct marginal-replies|depth-replies ROOT
  Verify calibration, any required confirmation, and both reserved trials independently.
  Use allocate play with 6 or 11 batches respectively for smoke and calibration. Skip selection.
  Example: porygon-search distill series allocate direct depth-replies panels
porygon-search distill series sampled|refit|masked|choices play smoke|calibration|confirmation|a|b BLOCK
  Play the chosen reply policy against the fitted filter with guarded work on both sides.
  Example: porygon-search distill series refit play smoke 0 > smoke-00.tsv
porygon-search distill series sampled|refit|masked|choices verify smoke|calibration|confirmation|trial DIRECTORY
  Check and score a complete paired comparison.
  Example: porygon-search distill series refit verify smoke traces
porygon-search distill generation play train|test BLOCK
  Record 32 games of the six-batch reply filter in both seats in the staged build.
  Example: porygon-search distill generation play train 0 > train-000.tsv
porygon-search distill generation verify train|test FILE
  Replay a complete split in seed order and check votes and CPU for both seats.
  Example: porygon-search distill generation verify train train.tsv
porygon-search distill generation value TRAIN.tsv TEST.tsv NEW_DIR
  Refit the win model only on the frozen eca24b7 filter's self-play and score complete games.
  Example: porygon-search distill generation value train.tsv test.tsv refit
porygon-search distill generation replies TRAIN.tsv TEST.tsv NEW_DIR
  Refit both reply models on eca24b7 self-play and compare with the parent on complete games.
  Example: porygon-search distill generation replies train.tsv test.tsv predicted
porygon-search distill generation pressure train|test FILE
  Measure reply forecasts and menu retention against the actual fitted player.
  Example: porygon-search distill generation pressure test test.tsv > coverage.tsv
porygon-search distill generation switches TRAIN.tsv TEST.tsv NEW_DIR
  Fit public matchup preferences conditional on switching in fitted OU self-play.
  Example: porygon-search distill generation switches train.tsv test.tsv targets
porygon-search distill generation capacity TRAIN.tsv TEST.tsv NEW_DIR
  Learn which opponent replies to keep at the original per-world search width on eca24b7 games.
  Example: porygon-search distill generation capacity train.tsv test.tsv ranks
porygon-search distill generation choices TRAIN.tsv TEST.tsv NEW_DIR
  Predict the parent action from the first five search histograms on eca24b7 self-play.
  Example: porygon-search distill generation choices train.tsv test.tsv choices
porygon-search distill allocate TRAIN.tsv TRAIN_PAIRS.tsv TEST.tsv TEST_PAIRS.tsv NEW_DIR
  Compare search allocations on the recorded decisions and learn from their terminal regret.
  Example: porygon-search distill allocate train.tsv a.tsv test.tsv b.tsv regret
porygon-search distill depth collect train|test BLOCK PARENT.tsv
  Continue matched pilot and full-search choices from the fitted parent archive.
  Example: porygon-search distill depth collect train 0 train.tsv > depth-000.tsv
porygon-search distill depth fit TRAIN.tsv TRAIN_PAIRS.tsv TEST.tsv TEST_PAIRS.tsv NEW_DIR
  Fit the value of further search and check the frozen stopping rule on the diagnostic split.
  Example: porygon-search distill depth fit train.tsv a.tsv test.tsv b.tsv depth
porygon-search distill marginal collect train|test BLOCK PARENT.tsv
  Change one opponent reply at a time. Continue each distinct resulting choice with the parent.
  Example: porygon-search distill marginal collect train 0 train.tsv > roots-000.tsv
porygon-search distill marginal fit TRAIN.tsv TRAIN_ROOTS.tsv TEST.tsv TEST_ROOTS.tsv NEW_DIR
  Recompute reply edits, verify full continuations and estimate their change in terminal score.
  Example: porygon-search distill marginal fit train.tsv roots.tsv test.tsv held.tsv marginal
porygon-search distill branches tera collect train|test BLOCK PARENT.tsv
  Compare each searched Tera choice with using the same legal move without Tera.
  Example: porygon-search distill branches tera collect train 0 train.tsv > tera-000.tsv
porygon-search distill branches tera verify train|test PARENT.tsv PAIRS.tsv
  Replay every eligible choice and both guarded continuations.
  Example: porygon-search distill branches tera verify train train.tsv tera.tsv
porygon-search distill branches tera fit TRAIN.tsv TRAIN_PAIRS.tsv TEST.tsv TEST_PAIRS.tsv NEW_DIR
  Learn the value of deferral on the training split and report diagnostic gains.
  Example: porygon-search distill branches tera fit train.tsv a.tsv test.tsv b.tsv result
porygon-search distill branches collect train|test BLOCK PARENT.tsv
  Continue paired attempts with the fitted parent in both seats. Emit one checked block.
  Example: porygon-search distill branches collect train 0 train.tsv > train-000.tsv
porygon-search distill branches verify train|test PARENT.tsv PAIRS.tsv
  Rebuild the forced prefixes from the parent archive and verify every continuation in order.
  Example: porygon-search distill branches verify train train.tsv pairs.tsv
porygon-search distill branches fit TRAIN.tsv TRAIN_PAIRS.tsv TEST.tsv TEST_PAIRS.tsv NEW_DIR
  Replay both splits, fit the advantage of the runner-up and test it alongside Tera conservation.
  Example: porygon-search distill branches fit train.tsv a.tsv test.tsv b.tsv gains
porygon-search distill branches prefer TRAIN.tsv TRAIN_PAIRS.tsv TEST.tsv TEST_PAIRS.tsv NEW_DIR
  Learn a ranking on terminal regret for each close pair and measure both seats on the diagnostic split.
  Example: porygon-search distill branches prefer train.tsv a.tsv test.tsv b.tsv preference";

fn range(first: u64, count: u64) -> Option<Range<u64>> {
    let end = first.checked_add(count)?;
    ((1..=32).contains(&count) && [SMOKE, TRAIN, TEST].iter()
        .any(|r| r.contains(&first) && end <= r.end)).then_some(first..end)
}

fn identity(engine: &Projection) -> Manifest {
    let mut hash = Fnv1a::new();
    hash.write(engine.name().as_bytes());
    hash.write(include_bytes!("distill.rs"));
    hash.write(include_bytes!("../../../crates/porygon/src/engine.rs"));
    Manifest::gen9ou("pikapro-teams:sets", format!("visits-selfplay-{}", hex(&hash.digest())))
}

fn checksum(manifest: &Manifest, seed: u64, game: RecordedBattle, trace: &str) -> String {
    let tape = Shard::new(manifest, seed, false, game.outcome, game.turns, game.decisions);
    let mut hash = Fnv1a::new();
    hash.write(&tape.encode());
    hash.write(trace.as_bytes());
    hex(&hash.digest())
}

fn menu(legal: &LegalActions) -> Vec<Choice> {
    if matches!(legal.request(), Request::TeamPreview { bring: 6 }) {
        super::PARTY.into_iter().filter_map(|i| map(super::Action::Switch(i), legal)).collect()
    } else {
        legal.slot(0).iter().copied().map(Choice::single).collect()
    }
}

fn counts(result: &MctsResult, legal: &LegalActions, menu: &[Choice]) -> Option<Vec<u32>> {
    let mut row = vec![None; menu.len()];
    for entry in &result.s1 {
        let choice = map(entry.move_choice, legal)?;
        let index = menu.iter().position(|&x| x == choice)?;
        if row[index].replace(entry.visits).is_some() { return None; }
    }
    let row: Vec<_> = row.into_iter().map(Option::unwrap_or_default).collect();
    (row.iter().sum::<u32>() == result.iteration_count).then_some(row)
}

struct Teacher<'a> {
    engine: &'a Projection,
    trace: &'a Mutex<String>,
}

impl Agent for Teacher<'_> {
    fn name(&self) -> &str { self.engine.name() }

    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        interrupt::checkpoint();
        let choices = menu(legal);
        let mut samples = Vec::new();
        let begin = read_clock(libc::CLOCK_PROCESS_CPUTIME_ID)?;
        let (chosen, searched) = self.engine.select(v, legal, rng, |sample| {
            samples.push(counts(sample, legal, &choices));
        })?;
        let elapsed = read_clock(libc::CLOCK_PROCESS_CPUTIME_ID)?.checked_sub(begin)?;
        let mut trace = self.trace.lock().ok()?;
        write!(trace, "\t{:?}|{}|{}|", v.me, format_choice(&chosen, 1), elapsed.as_nanos()).ok()?;
        if !searched { trace.push('-'); }
        for (sample, row) in samples.into_iter().enumerate() {
            if sample != 0 { trace.push(';'); }
            for (index, visits) in row?.into_iter().enumerate() {
                if index != 0 { trace.push(','); }
                write!(trace, "{visits}").ok()?;
            }
        }
        Some(chosen)
    }
}

fn record(manifest: &Manifest, engines: [&Projection;2], teams: [pikapro::Team;2], seed: u64) -> Result<String> {
    interrupt::checkpoint();
    let buffer = Mutex::new(String::new());
    let players = engines.map(|engine| Teacher { engine,trace:&buffer });
    let game = play_verified(&Runner::new([&players[0],&players[1]]),teams,seed)?;
    let trace = buffer.into_inner().map_err(|_| "lost trace")?;
    let row = format!("{seed}\t{}\t{}\t{}{trace}",game.outcome.as_str(),game.turns,game.decisions.len());
    Ok(format!("{}\t{row}",checksum(manifest,seed,game,&row)))
}

fn collect(seeds: Range<u64>) -> Result<()> {
    let engine = Projection::new(TEACHER)?;
    let manifest = identity(&engine);
    let source = Teams::gen9ou_sets()?;
    let mut block = String::new();
    for seed in seeds {
        let teams = continuations::matchup(&source, seed)?;
        let line = record(&manifest,[&engine;2],teams.clone(),seed)?;
        fit::replay(&manifest, teams, seed, &line, fit::Purpose::Check)?;
        writeln!(block, "{line}")?;
    }
    interrupt::checkpoint();
    std::io::stdout().lock().write_all(block.as_bytes())?;
    Ok(())
}

pub fn run(args: &[String]) -> Result<()> {
    interrupt::watch_signals()?;
    match args {
        [cmd, first, n] if cmd == "collect" => {
            let seeds = first.parse().ok().and_then(|start| range(start, n.parse().ok()?)).ok_or(HELP)?;
            collect(seeds)
        }
        [cmd, train, test, dir] if cmd == "fit" => fit::run(train.as_ref(), test.as_ref(), dir.as_ref()),
        [cmd, dir] if cmd == "transfer" => value::transfer(dir.as_ref()),
        #[cfg(porygon_leaf)]
        [cmd, train, test, dir] if cmd == "replies" => replies::run(train.as_ref(), test.as_ref(), dir.as_ref()),
        #[cfg(porygon_leaf)]
        [cmd, tail @ ..] if cmd == "series" => series::run(tail),
        #[cfg(porygon_leaf)]
        [cmd, tail @ ..] if cmd == "generation" => generation::run(tail),
        #[cfg(porygon_leaf)]
        [cmd, tail @ ..] if cmd == "depth" => branches::depth::run(tail),
        #[cfg(porygon_leaf)]
        [cmd, tail @ ..] if cmd == "marginal" => branches::single::run(tail),
        #[cfg(porygon_leaf)]
        [cmd, tail @ ..] if cmd == "branches" => branches::run(tail),
        #[cfg(porygon_leaf)]
        [cmd,train,a,test,b,out] if cmd=="allocate" =>
            replies::allocation::fit(train.as_ref(),a.as_ref(),test.as_ref(),b.as_ref(),out.as_ref()),
        [cmd, train, test, dir] if cmd == "value" => value::run(train.as_ref(), test.as_ref(), dir.as_ref()),
        _ => Err(HELP.into()),
    }
}

#[test]
fn blocks_cannot_cross_a_split_or_wrap_the_seed() {
    assert_eq!(range(SMOKE.start, 4), Some(SMOKE));
    assert_eq!(range(TEST.end-32, 32), Some(TEST.end-32..TEST.end));
    for (first, n) in [(0,1), (SMOKE.start,5), (TRAIN.start,0), (TRAIN.start,33),
                        (TRAIN.end-2,3), (TEST.end,1), (u64::MAX,1)] {
        assert_eq!(range(first,n), None);
    }
}
