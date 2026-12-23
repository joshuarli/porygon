//! Fits `judge::WEIGHTS` to who won battles between planners.

use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::thread;

use pikapro::Battle;
use pikapro::BattleOptions;
use pikapro::Format;
use pikapro::SideId;
use pikapro_rl::baselines::SimpleHeuristicsPolicy;
use pikapro_rl::eval;
use pikapro_teams::Mode;
use pikapro_teams::TeamGenerator;
use pikapro_view::HpReport;

use super::judge::FEATURES;
use super::*;

const FORMAT: &str = "gen9randomdoublesbattle";
/// Of every so many games, one is held out to measure the fit.
const HOLD_OUT: u64 = 5;
const RIDGE: f64 = 5.0;

/// A position one seat faced, as it understood it.
struct Row {
    game: u64,
    won: f64,
    leads: Weights,
    by_hand: f32,
}

#[derive(Debug)]
struct Recorder<'a> {
    planner: &'a Planner,
    dex: &'static Dex,
    seen: Mutex<Vec<(Weights, f32)>>,
}

impl Policy for Recorder<'_> {
    fn choose(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Choice {
        if matches!(legal.request(), Request::Move) {
            let mut dice = BattleRng::new(Seed::fast(rng.random(u32::MAX).into()));
            let world = World::imagine(view, &self.planner.prior, false, &mut dice);
            let row = (judge::leads(&world, &judge::Threats::new(&world, self.dex)), playout::value(&world));
            self.seen.lock().expect("no panics").push(row);
        }
        self.planner.choose(view, legal, rng)
    }
}

fn planner(style: Style) -> Planner {
    let dex = Format::by_id(FORMAT).expect("a known format").dex;
    let teams = RandomBattle::for_format(FORMAT).expect("a team generator");
    let fallback = SimpleHeuristicsPolicy::new().with_setup_moves().with_request_tera_type();
    Planner::new(dex, teams, Arc::new(fallback), Duration::MAX, style)
}

/// Plays `planner` against itself in `games` battles.
fn self_play(planner: &Planner, first: u64, games: u64) -> Vec<Row> {
    let format = Format::by_id(FORMAT).expect("a known format");
    let generator = TeamGenerator::new(&format, Mode::Sets).expect("a team generator");
    let next = AtomicU64::new(first);
    let play = |game: u64| {
        let teams = [2 * game, 2 * game + 1].map(|seed| generator.team(seed).expect("a team"));
        let options = BattleOptions::new(Seed::fast(game));
        let mut battle = Battle::new(format.clone(), teams.clone(), options).expect("a battle");
        let seats = [0, 1].map(|_| Recorder { planner, dex: format.dex, seen: Mutex::default() });
        let mut rngs = [1, 2].map(|side| BattleRng::new(Seed::fast(game * 7 + side)));
        let [one, two] = &seats;
        let result = eval::play(&mut battle, [&teams[0], &teams[1]], [one, two], &mut rngs, HpReport::Percent);
        let winner = result.expect("a finished battle").winner;
        let mut rows = Vec::new();
        for (seat, side) in seats.into_iter().zip(SideId::BOTH) {
            let Some(winner) = winner else { break };
            let won = f64::from(u8::from(winner == side));
            let seen = seat.seen.into_inner().expect("no panics");
            rows.extend(seen.into_iter().map(|(leads, by_hand)| Row { game, won, leads, by_hand }));
        }
        rows
    };
    let work = || {
        let mut rows = Vec::new();
        loop {
            let game = next.fetch_add(1, Ordering::Relaxed);
            if game >= first + games {
                return rows;
            }
            rows.extend(play(game));
        }
    };
    let mut rows: Vec<Row> = thread::scope(|scope| {
        let workers = thread::available_parallelism().map_or(1, usize::from);
        let workers: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
        workers.into_iter().flat_map(|worker| worker.join().expect("no panics")).collect()
    });
    rows.sort_by_key(|row| row.game);
    rows
}

fn chance(row: &Row, weights: &[f64; FEATURES]) -> f64 {
    let lead: f64 = row.leads.iter().zip(weights).map(|(lead, weight)| f64::from(*lead) * weight).sum();
    1.0 / (1.0 + (-lead).exp())
}

/// Logistic regression with a ridge, by Newton's method.
fn fit(rows: &[&Row]) -> [f64; FEATURES] {
    let mut weights = [0.0; FEATURES];
    for _ in 0..12 {
        let mut system = [[0.0; FEATURES + 1]; FEATURES];
        for (at, line) in system.iter_mut().enumerate() {
            line[at] = RIDGE;
            line[FEATURES] = -RIDGE * weights[at];
        }
        for row in rows {
            let chance = chance(row, &weights);
            let leads = row.leads.map(f64::from);
            for (line, lead) in system.iter_mut().zip(leads) {
                for (cell, other) in line.iter_mut().zip(leads) {
                    *cell += chance * (1.0 - chance) * lead * other;
                }
                line[FEATURES] += (row.won - chance) * lead;
            }
        }
        for at in 0..FEATURES {
            let pivot = system[at].map(|cell| cell / system[at][at]);
            for line in &mut system {
                let factor = line[at];
                for (cell, pivot) in line.iter_mut().zip(pivot) {
                    *cell -= factor * pivot;
                }
            }
            system[at] = pivot;
        }
        for (weight, line) in weights.iter_mut().zip(system) {
            *weight += line[FEATURES];
        }
    }
    weights
}

/// The mean log loss of `chance`: lower is better, and always saying one half gives 0.693.
fn loss(rows: &[&Row], chance: impl Fn(&Row) -> f64) -> f64 {
    let loss = |row: &&Row| {
        let chance = chance(row).clamp(1e-6, 1.0 - 1e-6);
        -(row.won * chance.ln() + (1.0 - row.won) * (1.0 - chance).ln())
    };
    rows.iter().map(loss).sum::<f64>() / rows.len() as f64
}

fn fit_and_report(rows: &[Row]) -> Weights {
    let (held_out, used): (Vec<&Row>, Vec<&Row>) = rows.iter().partition(|row| row.game % HOLD_OUT == 0);
    let weights = fit(&used);
    let by_hand = loss(&held_out, |row| f64::from(row.by_hand));
    let fitted = loss(&held_out, |row| chance(row, &weights));
    println!("{} positions, {} held out: loss {fitted:.4}, by hand {by_hand:.4}", rows.len(), held_out.len());
    let weights = weights.map(|weight| weight as f32);
    println!("{weights:.3?}");
    weights
}

#[test]
#[ignore = "a fit from 7000 battles, not a check"]
fn fit_weights() {
    let mut rows = self_play(&planner(Style::Foresight), 500_000, 3000);
    let weights = fit_and_report(&rows);
    rows.extend(self_play(&Planner { weights, ..planner(Style::Tactician) }, 600_000, 4000));
    fit_and_report(&rows);
}
