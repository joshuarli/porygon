//! Trains `net` on who won battles between planners. Three tests that check nothing do the work, all in
//! the directory `PLAY_LEARN` names: `collect` plays battles onto a tape, `train` fits a network to
//! tapes, and `screen` plays networks against another planner. `docs/play.md` gives the commands.

use std::collections::HashMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use pikapro::Battle;
use pikapro::BattleOptions;
use pikapro::BattleRng;
use pikapro::Choice;
use pikapro::Format;
use pikapro::LegalActions;
use pikapro::Request;
use pikapro::Seed;
use pikapro::SideId;
use pikapro::Team;
use pikapro_rl::baselines::SimpleHeuristicsPolicy;
use pikapro_rl::eval;
use pikapro_rl::policy::Policy;
use pikapro_teams::Mode;
use pikapro_teams::TeamGenerator;
use pikapro_teams::random_battle::RandomBattle;
use pikapro_view::HpReport;
use pikapro_view::PlayerView;

use super::Effort;
use super::Planner;
use super::Style;
use super::judge;
use super::judge::Weights;
use super::net::HALF;
use super::net::Matchups;
use super::net::Net;
use super::net::Rows;
use super::net::SET;
use super::net::Seen;
use super::net::Tables;
use super::net::WIDTH;
use super::net::add;
use super::net::see;
use super::world::FOE;
use super::world::MINE;
use super::world::Prior;
use super::world::World;

const HOLD_OUT: u64 = 10;
/// One choice in this many is random, so that the network also sees where bad play leads.
const STRAY: u32 = 30;
const BATCH: usize = 2048;
const RATE: f32 = 1e-3;
const DECAY: f32 = 1e-2;

pub fn format() -> Format {
    let id = env::var("PLAY_LEARN_FORMAT").unwrap_or_else(|_| "gen9randomdoublesbattle".into());
    Format::by_id(&id).unwrap_or_else(|| panic!("PLAY_LEARN_FORMAT names no format: {id}"))
}

pub fn generator(format: &Format) -> RandomBattle {
    RandomBattle::for_format(format.id).unwrap_or_else(|| panic!("{} has no team generator", format.id))
}

/// Writes a whole file or none of it.
fn write(name: &str, bytes: &[u8]) {
    let part = dir().join(format!("{name}.part"));
    fs::write(&part, bytes).expect("a written file");
    fs::rename(&part, dir().join(name)).expect("a file in its place");
}

pub fn number(name: &str, default: u64) -> u64 {
    env::var(name).ok().map_or(default, |text| text.parse().expect("a number"))
}

pub fn dir() -> PathBuf {
    env::var_os("PLAY_LEARN").expect("PLAY_LEARN names a directory").into()
}

fn threads() -> usize {
    number("PLAY_LEARN_THREADS", 12) as usize
}

/// A planner of `style` that rates positions with `net`.
fn planner(net: Option<Net>, style: Style, quick: bool) -> Planner {
    let format = format();
    let teams = generator(&format);
    let fallback = SimpleHeuristicsPolicy::new().with_setup_moves().with_request_tera_type();
    let effort = if quick {
        Effort {
            rounds: [(usize::MAX, 6), (24, 10), (8, 16), (3, 24)],
            foreseen: if net.is_some() { 18 } else { 6 },
            replies: [(usize::MAX, 2), (8, 4), (3, 8)], share: 3, further: 0, trust: 0.0, inner: 1,
        }
    } else {
        style.effort()
    };
    Planner { effort, net, ..Planner::new(format.dex, teams, Arc::new(fallback), Duration::MAX, style) }
}

/// Runs `work` for every number in `first..first + count`, in order of the numbers.
pub fn spread<T: Send>(first: u64, count: u64, work: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let next = AtomicU64::new(first);
    let mut found: Vec<(u64, T)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads())
            .map(|_| {
                scope.spawn(|| {
                    let mut found = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        if at >= first + count {
                            return found;
                        }
                        found.push((at, work(at)));
                    }
                })
            })
            .collect();
        workers.into_iter().flat_map(|worker| worker.join().expect("no panics")).collect()
    });
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, value)| value).collect()
}

fn play(format: &Format, game: u64, teams: &[Team; 2], seats: [&dyn Policy; 2]) -> Option<SideId> {
    let mut battle = Battle::new(format.clone(), teams.clone(), BattleOptions::new(Seed::fast(game))).expect("a battle");
    let mut rngs = [1, 2].map(|side| BattleRng::new(Seed::fast(game * 7 + side)));
    eval::play(&mut battle, [&teams[0], &teams[1]], seats, &mut rngs, HpReport::Percent)
        .expect("a finished battle")
        .winner
}

/// Plays as `planner` with a few random choices and notes each choice's place in the legal list.
#[derive(Debug)]
struct Recorder<'a> {
    planner: &'a Planner,
    tape: Mutex<Vec<u16>>,
}

impl Policy for Recorder<'_> {
    fn choose(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Choice {
        let options = legal.joint();
        let at = if rng.random(STRAY) == 0 {
            rng.random(options.len() as u32) as usize
        } else {
            let choice = self.planner.choose(view, legal, rng);
            options.iter().position(|option| *option == choice).expect("a legal choice")
        };
        self.tape.lock().expect("no panics").push(at as u16);
        options[at]
    }
}

/// Makes the choices of a tape again and keeps the positions they were made in.
#[derive(Debug)]
struct Player<'a> {
    prior: &'a Prior,
    tape: Mutex<std::vec::IntoIter<u16>>,
    seen: Mutex<HashMap<u16, World>>,
}

impl Policy for Player<'_> {
    fn choose(&self, view: &PlayerView<'_>, legal: &LegalActions, _: &mut BattleRng) -> Choice {
        if matches!(legal.request(), Request::Move) {
            let world = World::imagine(view, self.prior, true, &mut BattleRng::new(Seed::fast(1)));
            self.seen.lock().expect("no panics").insert(view.public.turn, world);
        }
        let at = self.tape.lock().expect("no panics").next().expect("a choice for every request");
        legal.joint()[usize::from(at)]
    }
}

#[test]
#[ignore = "plays the battles the network learns from"]
fn collect() {
    let (first, games) = (number("PLAY_LEARN_FIRST", 1_000_000), number("PLAY_LEARN_GAMES", 7000));
    let format = format();
    let generator = TeamGenerator::new(&format, Mode::Sets).expect("a team generator");
    let planner = match env::var("PLAY_LEARN_NET") {
        Ok(name) => planner(Some(load(&name)), Style::Mastermind, true),
        Err(_) => planner(None, Style::Tactician, true),
    };
    let start = Instant::now();
    let lines = spread(first, games, |game| {
        let teams = [2 * game, 2 * game + 1].map(|seed| generator.team(seed).expect("a team"));
        let seats = [0, 1].map(|_| Recorder { planner: &planner, tape: Mutex::default() });
        let [one, two] = &seats;
        let winner = play(&format, game, &teams, [one, two]).map_or(2, SideId::index);
        let mut line = format!("{game} {winner}");
        for seat in seats {
            line.push_str(" |");
            for at in seat.tape.into_inner().expect("no panics") {
                write!(line, " {at}").expect("text");
            }
        }
        line
    });
    println!("{games} games in {:?}", start.elapsed());
    write(&format!("{first}.tape"), (lines.join("\n") + "\n").as_bytes());
}

struct Row {
    game: u64,
    won: f32,
    /// What the network is taught, between the result and what the next positions promise.
    aim: f32,
    seen: Seen,
    sets: [Vec<pikapro::util::StackVec<u16, 8>>; 2],
}

/// The positions of the taped games, with both teams as they really were.
fn read(tapes: &[String], limit: usize) -> Vec<Row> {
    let format = format();
    let generator = TeamGenerator::new(&format, Mode::Sets).expect("a team generator");
    let prior = Prior::new(format.dex, self::generator(&format));
    let tables = Tables::new(format.dex);
    let text: String = tapes.iter().map(|name| fs::read_to_string(dir().join(name)).expect("a tape")).collect();
    let lines: Vec<&str> = text.lines().take(limit).collect();
    spread(0, lines.len() as u64, |at| {
        let mut parts = lines[at as usize].split(" |");
        let head: Vec<u64> = parts.next().expect("a head").split(' ').map(|n| n.parse().expect("a number")).collect();
        let (game, winner) = (head[0], head[1]);
        let teams = [2 * game, 2 * game + 1].map(|seed| generator.team(seed).expect("a team"));
        let seats = [0, 1].map(|_| {
            let tape: Vec<u16> =
                parts.next().expect("a side").split_whitespace().map(|n| n.parse().expect("a number")).collect();
            Player { prior: &prior, tape: Mutex::new(tape.into_iter()), seen: Mutex::default() }
        });
        let [one, two] = &seats;
        let again = play(&format, game, &teams, [one, two]).map_or(2, SideId::index) as u64;
        assert_eq!(again, winner, "game {game} replays");
        if winner == 2 {
            return Vec::new();
        }
        let [mut mine, foe] = seats.map(|seat| seat.seen.into_inner().expect("no panics"));
        let mut rows: Vec<(u16, Row)> = foe
            .into_iter()
            .filter_map(|(turn, foe)| {
                let mut world = mine.remove(&turn)?;
                world.squads[FOE] = foe.squads[MINE];
                let sets = world.squads.map(|squad| squad.fighters.iter().map(|fighter| tables.of(fighter)).collect());
                let won = f32::from(u8::from(winner == 0));
                let row = Row { game, won, aim: won, seen: see(&world, format.dex, &Matchups::new(&world, format.dex)), sets };
                Some((turn, row))
            })
            .collect();
        rows.sort_by_key(|(turn, _)| *turn);
        rows.into_iter().map(|(_, row)| row).collect()
    })
    .into_iter()
    .flatten()
    .collect()
}

fn sheet(net: &Net, row: &Row) -> Rows {
    let mut sheet = Rows::default();
    for (fighters, sums) in row.sets.iter().zip(&mut sheet) {
        for (rows, sum) in fighters.iter().zip(sums) {
            for &row in rows.iter() {
                add(sum, &net.sets[usize::from(row)], 1.0);
            }
        }
    }
    sheet
}

fn chance(net: &Net, row: &Row) -> f32 {
    net.chance(&row.seen, &sheet(net, row))
}

/// Adds the slope of one row's log loss to `slope`.
fn learn(net: &Net, row: &Row, slope: &mut Net) {
    let seen = &row.seen;
    let sheet = sheet(net, row);
    let (fighters, halves) = net.halves(seen, &sheet);
    let mut odds: f32 = seen.leads.iter().zip(&net.leads).map(|(lead, weight)| lead * weight).sum();
    let sides = [MINE, FOE].map(|side| {
        let joined = Net::join(seen, &halves, side);
        let deep = net.deep(&joined);
        (joined, deep)
    });
    for ((_, deep), sign) in sides.iter().zip([1.0, -1.0]) {
        odds += sign * deep.iter().zip(&net.out).map(|(cell, weight)| cell * weight).sum::<f32>();
    }
    let error = 1.0 / (1.0 + (-odds).exp()) - row.aim;
    add(&mut slope.leads, &seen.leads, error);
    let mut below = [[0.0; HALF]; 2];
    for (side, ((joined, deep), sign)) in sides.iter().zip([1.0, -1.0]).enumerate() {
        add(&mut slope.out, deep, error * sign);
        let mut back = net.out;
        for (back, cell) in back.iter_mut().zip(deep) {
            *back *= if *cell > 0.0 { error * sign } else { 0.0 };
        }
        for (at, &cell) in joined.iter().enumerate() {
            if cell != 0.0 {
                add(&mut slope.joined[at], &back, cell);
            }
            if at < 2 * HALF {
                let pull: f32 = net.joined[at].iter().zip(&back).map(|(weight, back)| weight * back).sum();
                if at < HALF { below[side][at] += pull } else { below[1 - side][at - HALF] += pull }
            }
        }
    }
    for side in [MINE, FOE] {
        for (at, place) in seen.places[side].iter().enumerate() {
            let Some(on_field) = *place else { continue };
            let start = if on_field { 0 } else { WIDTH };
            let mut back = [0.0; WIDTH];
            back.copy_from_slice(&below[side][start..start + WIDTH]);
            for (back, cell) in back.iter_mut().zip(&fighters[side][at]) {
                if *cell <= 0.0 {
                    *back = 0.0;
                }
            }
            for (line, &cell) in slope.states.iter_mut().zip(&seen.states[side][at]) {
                if cell != 0.0 {
                    add(line, &back, cell);
                }
            }
            for &set in row.sets[side][at].iter() {
                for (cell, back) in slope.sets[usize::from(set)].iter_mut().zip(back) {
                    *cell += back;
                }
            }
        }
    }
}

fn loss(rows: &[&Row], chance: impl Fn(&Row) -> f32 + Sync) -> f64 {
    let one = |row: &Row| {
        let chance = f64::from(chance(row)).clamp(1e-6, 1.0 - 1e-6);
        let won = f64::from(row.won);
        -(won * chance.ln() + (1.0 - won) * (1.0 - chance).ln())
    };
    let one = &one;
    let parts: f64 = thread::scope(|scope| {
        let parts: Vec<_> = rows
            .chunks(rows.len().div_ceil(threads()))
            .map(|part| scope.spawn(move || part.iter().map(|row| one(row)).sum::<f64>()))
            .collect();
        parts.into_iter().map(|part| part.join().expect("no panics")).sum()
    });
    parts / rows.len() as f64
}

/// Moves each position's aim toward what `teachers` expect of the positions after it.
fn smooth(rows: &mut [Row], teachers: &[Net], trust: f32) {
    let expected = spread(0, rows.len() as u64, |at| {
        teachers.iter().map(|net| chance(net, &rows[at as usize])).sum::<f32>() / teachers.len() as f32
    });
    for at in (0..rows.len() - 1).rev() {
        if rows[at].game == rows[at + 1].game {
            rows[at].aim = trust * rows[at + 1].aim + (1.0 - trust) * expected[at + 1];
        }
    }
}

fn save(net: &Net, name: &str) {
    let mut net = net.clone();
    let bytes: Vec<u8> = net.cells().flat_map(|cell| cell.to_le_bytes()).collect();
    write(name, &bytes);
}

fn load(name: &str) -> Net {
    use super::net::{DEEP, FIELD, HALF, SET, SIDE, STATE};
    let bytes = fs::read(dir().join(name)).expect("a saved network");
    let tables = Tables::new(format().dex);
    let (s, w, d) = (12usize, 32usize, 32usize);
    let half = 2 * w + SIDE;
    let small = tables.rows * s + STATE * w + (2 * half + FIELD) * d + d + judge::FEATURES;
    let mut net = Net::zero(tables);
    if bytes.len() != 4 * small {
        assert_eq!(bytes.len(), 4 * net.cells().count(), "a known shape");
        return Net::parse(format().dex, &bytes);
    }
    let mut cells = bytes.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b));
    assert!(SET >= s && WIDTH >= w && DEEP >= d);
    for row in &mut net.sets { for c in &mut row[..s] { *c = cells.next().unwrap(); } }
    for row in &mut net.states { for c in &mut row[..w] { *c = cells.next().unwrap(); } }
    for at in 0..2 * half + FIELD {
        let to = if at >= 2 * half { 2 * HALF + at - 2 * half } else {
            let (h, i) = (at / half, at % half);
            h * HALF + if i < w { i } else if i < 2 * w { WIDTH + i - w } else { 2 * WIDTH + i - 2 * w }
        };
        for c in &mut net.joined[to][..d] { *c = cells.next().unwrap(); }
    }
    for c in &mut net.out[..d] { *c = cells.next().unwrap(); }
    for c in &mut net.leads { *c = cells.next().unwrap(); }
    assert!(cells.next().is_none());
    net
}

/// Adam with weight decay, over shuffled batches.
fn descend(rows: &[&Row], held_out: &[&Row], epochs: u64, seed: u64) -> Net {
    let mut rng = BattleRng::new(Seed::fast(seed));
    let tables = Tables::new(format().dex);
    let mut net = Net::zero(tables);
    let mut uniform = |size: f32| (rng.random(1 << 20) as f32 / (1 << 19) as f32 - 1.0) * size;
    net.sets.iter_mut().flatten().for_each(|cell| *cell = uniform(0.05));
    net.states.iter_mut().flatten().for_each(|cell| *cell = uniform(0.3));
    net.joined.iter_mut().flatten().for_each(|cell| *cell = uniform(0.15));
    net.out.iter_mut().for_each(|cell| *cell = uniform(0.2));
    net.leads = judge::WEIGHTS;
    let size = net.cells().count();
    let mut moments = vec![[0.0f32; 2]; size];
    let mut order: Vec<u32> = (0..rows.len() as u32).collect();
    let steps = epochs as f32 * rows.len().div_ceil(BATCH) as f32;
    let mut step = 0i32;
    let mut best = (f64::MAX, net.clone());
    for epoch in 0..epochs {
        for at in (1..order.len()).rev() {
            order.swap(at, rng.random(at as u32 + 1) as usize);
        }
        for batch in order.chunks(BATCH) {
            let shared = &net;
            let slopes: Vec<Net> = thread::scope(|scope| {
                let workers: Vec<_> = batch
                    .chunks(batch.len().div_ceil(threads()))
                    .map(|part| {
                        scope.spawn(move || {
                            let mut slope = Net::zero(tables);
                            for &at in part {
                                learn(shared, rows[at as usize], &mut slope);
                            }
                            slope
                        })
                    })
                    .collect();
                workers.into_iter().map(|worker| worker.join().expect("no panics")).collect()
            });
            let mut total = vec![0.0f32; size];
            for mut slope in slopes {
                for (total, cell) in total.iter_mut().zip(slope.cells()) {
                    *total += *cell;
                }
            }
            step += 1;
            let rate = RATE * 0.5 * (1.0 + (std::f32::consts::PI * step as f32 / steps).cos()) + 1e-5;
            let fade = [1.0 - 0.9f32.powi(step), 1.0 - 0.999f32.powi(step)];
            let set_cells = tables.rows * SET;
            for (at, ((cell, slope), [first, second])) in net.cells().zip(total).zip(&mut moments).enumerate() {
                let decay = if at < set_cells { 0.0 } else { DECAY };
                let slope = slope / batch.len() as f32;
                *first += 0.1 * (slope - *first);
                *second += 0.001 * (slope * slope - *second);
                *cell -= rate * ((*first / fade[0]) / ((*second / fade[1]).sqrt() + 1e-8) + decay * *cell);
            }
        }
        let now = loss(held_out, |row| chance(&net, row));
        println!("epoch {epoch}: train {:.4}, held out {now:.4}", loss(&rows[..rows.len().min(50_000)], |row| chance(&net, row)));
        if now < best.0 {
            best = (now, net.clone());
        }
    }
    best.1
}

#[test]
#[ignore = "trains the network, not a check"]
fn train() {
    let tapes: Vec<String> = env::var("PLAY_LEARN_TAPES").expect("tapes").split(',').map(String::from).collect();
    let name = env::var("PLAY_LEARN_OUT").expect("a name");
    let start = Instant::now();
    let mut rows = read(&tapes, number("PLAY_LEARN_GAMES", u64::MAX) as usize);
    if let Ok(teachers) = env::var("PLAY_LEARN_TEACHERS") {
        let teachers: Vec<Net> = teachers.split(',').map(load).collect();
        smooth(&mut rows, &teachers, number("PLAY_LEARN_TRUST", 70) as f32 / 100.0);
    }
    let (held_out, used): (Vec<&Row>, Vec<&Row>) = rows.iter().partition(|row| row.game % HOLD_OUT == 0);
    let plain = |weights: &Weights, row: &Row| {
        let lead: f32 = row.seen.leads.iter().zip(weights).map(|(lead, weight)| lead * weight).sum();
        1.0 / (1.0 + (-lead).exp())
    };
    println!("{} positions, {} held out, read in {:?}", rows.len(), held_out.len(), start.elapsed());
    println!("tactician {:.4}", loss(&held_out, |row| plain(&judge::WEIGHTS, row)));
    let start = Instant::now();
    let net = descend(&used, &held_out, number("PLAY_LEARN_EPOCHS", 3), number("PLAY_LEARN_SEED", 1));
    println!("trained in {:?}", start.elapsed());
    save(&net, &name);
}

/// The first player's score in mirrored pairs of battles, and its standard error.
fn duel(players: [&dyn Policy; 2], first: u64, pairs: u64) -> (f64, f64) {
    let format = format();
    let generator = TeamGenerator::new(&format, Mode::Sets).expect("a team generator");
    let scores = spread(first, pairs, |game| {
        let teams = [2 * game, 2 * game + 1].map(|seed| generator.team(seed).expect("a team"));
        let points = |winner: Option<SideId>, seat| winner.map_or(0.5, |side| f64::from(u8::from(side == seat)));
        let one = play(&format, game, &teams, [players[0], players[1]]);
        let two = play(&format, game, &teams, [players[1], players[0]]);
        (points(one, SideId::BOTH[0]) + points(two, SideId::BOTH[1])) / 2.0
    });
    let count = scores.len() as f64;
    let mean = scores.iter().sum::<f64>() / count;
    let spread = scores.iter().map(|score| (score - mean).powi(2)).sum::<f64>() / (count - 1.0);
    (mean, (spread / count).sqrt())
}

#[test]
#[ignore = "plays networks against another planner, not a check"]
fn screen() {
    let nets = env::var("PLAY_LEARN_NETS").expect("networks");
    let quick = number("PLAY_LEARN_QUICK", 1) == 1;
    let player = |name: &str| -> Box<dyn Policy> {
        match name {
            "heuristic" => Box::new(SimpleHeuristicsPolicy::new().with_setup_moves().with_request_tera_type()),
            "tactician" => Box::new(planner(None, Style::Tactician, quick)),
            net if net.contains("@trial") => {
                let (net, knobs) = net.split_once("@trial").expect("a trial");
                let mut made = planner(Some(load(net)), Style::Mastermind, quick);
                for knob in knobs.split('+').filter(|knob| !knob.is_empty()) {
                    let (name, value) = knob.split_once('=').expect("a knob");
                    let value: f32 = value.parse().expect("a number");
                    match name {
                        "battles" => {
                            made.effort.rounds.iter_mut().for_each(|round| round.1 = (round.1 as f32 * value) as u32);
                            made.effort.foreseen = (made.effort.foreseen as f32 * value) as usize;
                        }
                        "replies" => made.effort.replies.iter_mut().for_each(|round| round.1 = (round.1 as f32 * value) as u32),
                        "share" => made.effort.share = value as u64,
                        "further" => made.effort.further = value as usize,
                        "trust" => made.effort.trust = value,
                        "inner" => made.effort.inner = value as usize,
                        _ => panic!("no knob {name}"),
                    }
                }
                Box::new(made)
            }
            net => match net.strip_suffix("@strategist") {
                Some(net) => Box::new(planner(Some(load(net)), Style::Strategist, quick)),
                None => Box::new(planner(Some(load(net)), Style::Mastermind, quick)),
            },
        }
    };
    let rival = player(&env::var("PLAY_LEARN_RIVAL").unwrap_or_else(|_| "tactician".into()));
    for name in nets.split(',') {
        let net = player(name);
        let start = Instant::now();
        let (score, error) = duel([&*net, &*rival], number("PLAY_LEARN_FIRST", 9_000_000), number("PLAY_LEARN_PAIRS", 300));
        println!("{name}: {score:.3} +- {:.3} in {:?}", 1.96 * error, start.elapsed());
    }
}
