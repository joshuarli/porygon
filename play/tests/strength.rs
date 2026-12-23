//! Mirrored matches between the opponents `make play` offers. The unit is a pair: one battle seed
//! and its two teams, played once each way round. Run by hand:
//! `PLAY_STRENGTH_MATCHES=tactician@250:foresight@250 PLAY_STRENGTH_PAIRS=500 \
//!  cargo test --release --test strength -- --ignored --nocapture`.
//! `id@ms` gives an opponent a time budget; without one its work is fixed and its games repeat.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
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
use pikapro::Seed;
use pikapro::SideId;
use pikapro_protocol::choice::format_choice;
use pikapro_rl::env::episode_seed;
use pikapro_rl::eval;
use pikapro_rl::policy::Policy;
use pikapro_rl::teams;
use pikapro_teams::Mode;
use pikapro_teams::TeamGenerator;
use pikapro_view::HpReport;
use pikapro_view::PlayerView;
use porygon::contract::DONOR_REV;
use porygon_play::agents::AgentKind;

#[path = "../../crates/porygon/examples/arena/interval.rs"]
mod interval;

/// Half points a pair can give the first player: 0 to 4.
type Pairs = [usize; 5];

/// The first player's score and its 95% interval, from pairs drawn independently.
fn score(pairs: &Pairs) -> (f64, f64, f64) {
    let count: usize = pairs.iter().sum();
    let points: usize = pairs.iter().enumerate().map(|(points, pairs)| points * pairs).sum();
    let mut reversed = *pairs;
    reversed.reverse();
    let share = |difference: f64| f64::midpoint(difference, 1.0);
    let low = share(interval::lower_at(pairs, 40.0));
    let high = share(-interval::lower_at(&reversed, 40.0));
    (points as f64 / (4 * count) as f64, low, high)
}

fn thread_time() -> Duration {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `time` is a valid timespec for the call to fill in.
    assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &raw mut time) }, 0);
    Duration::new(time.tv_sec.try_into().expect("a positive time"), time.tv_nsec.try_into().expect("a positive time"))
}

struct Entrant {
    name: String,
    budget: Option<Duration>,
    policy: Arc<dyn Policy>,
}

impl Entrant {
    fn new(name: &str, format: &str) -> Self {
        let (id, budget) = name.split_once('@').map_or((name, None), |(id, budget)| {
            (id, Some(Duration::from_millis(budget.parse().expect("a budget in milliseconds"))))
        });
        let kind = AgentKind::from_id(id).expect("a known opponent");
        let policy = kind.policy(format, budget.unwrap_or(Duration::MAX)).expect("the opponent plays the format");
        Self { name: name.into(), budget, policy }
    }
}

/// What one player did in one game.
#[derive(Debug, Default)]
struct Played {
    times: Vec<Duration>,
    cpu: Duration,
    choices: String,
}

#[derive(Debug)]
struct Seat<'a> {
    policy: &'a dyn Policy,
    played: Mutex<Played>,
}

impl Policy for Seat<'_> {
    fn choose(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Choice {
        let (start, cpu) = (Instant::now(), thread_time());
        let choice = self.policy.choose(view, legal, rng);
        let (taken, cpu) = (start.elapsed(), thread_time() - cpu);
        assert!(legal.is_legal(&choice), "{choice:?} is not legal");
        let mut played = self.played.lock().expect("no timed choice panicked");
        played.times.push(taken);
        played.cpu += cpu;
        if !played.choices.is_empty() {
            played.choices.push(';');
        }
        played.choices.push_str(&format_choice(&choice, view.own.active.len()));
        choice
    }
}

/// One game: half points for the first entrant, turns, and what each entrant did.
struct Game {
    points: usize,
    turns: u16,
    played: [Played; 2],
}

fn play(entrants: &[Entrant; 2], format: &Format, generator: &TeamGenerator, seed: u64) -> [Game; 2] {
    let sheets = teams::pair(generator, seed).expect("two teams");
    let teams = [&sheets[0].team, &sheets[1].team];
    [[0, 1], [1, 0]].map(|seats| {
        let options = BattleOptions::new(Seed::fast(seed));
        let mut battle = Battle::new(format.clone(), teams.map(Clone::clone), options).expect("a battle");
        let players = seats.map(|at| Seat { policy: &*entrants[at].policy, played: Mutex::default() });
        // The donor's own evaluator seeds its players this way, so fixed-work scores agree with it.
        let mut rngs = [1, 2].map(|seat: u64| {
            BattleRng::new(Seed::fast(
                seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seat.wrapping_mul(0xBF58_476D_1CE4_E5B9),
            ))
        });
        let result = eval::play(&mut battle, teams, [&players[0], &players[1]], &mut rngs, HpReport::Percent)
            .expect("a finished battle");
        let first = if seats[0] == 0 { SideId::P1 } else { SideId::P2 };
        let mut played = players.map(|player| player.played.into_inner().expect("no timed choice panicked"));
        if seats[0] == 1 {
            played.reverse();
        }
        Game {
            points: result.winner.map_or(1, |winner| if winner == first { 2 } else { 0 }),
            turns: result.turns,
            played,
        }
    })
}

fn milliseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// One line a pair, then one line a game with every choice made in it.
fn receipts(header: &str, entrants: &[Entrant; 2], rows: &[(u64, [Game; 2])]) -> [String; 2] {
    let [first, second] = entrants.each_ref().map(|entrant| &entrant.name);
    let mut pairs = format!(
        "{header}\npair\tbattle_seed\t{first}_as_p1\t{first}_as_p2\tturns\t{first}_decisions\t{second}_decisions\t\
         {first}_cpu_ms\t{second}_cpu_ms\n",
    );
    let mut games = format!("{header}\npair\t{first}_seat\t{first}_choices\t{second}_choices\n");
    for (at, (seed, played)) in rows.iter().enumerate() {
        let points = played.each_ref().map(|game| game.points as f64 / 2.0);
        let turns: u16 = played.iter().map(|game| game.turns).sum();
        let decisions = [0, 1].map(|who| played.iter().map(|game| game.played[who].times.len()).sum::<usize>());
        let cpu = [0, 1].map(|who| milliseconds(played.iter().map(|game| game.played[who].cpu).sum()));
        writeln!(
            pairs, "{at}\t{seed}\t{}\t{}\t{turns}\t{}\t{}\t{:.1}\t{:.1}",
            points[0], points[1], decisions[0], decisions[1], cpu[0], cpu[1],
        ).expect("writing to a string cannot fail");
        for (game, seat) in played.iter().zip(["p1", "p2"]) {
            writeln!(games, "{at}\t{seat}\t{}\t{}", game.played[0].choices, game.played[1].choices)
                .expect("writing to a string cannot fail");
        }
    }
    [pairs, games]
}

#[test]
fn the_interval_holds_the_score_and_mirrors() {
    let pairs = [20, 5, 100, 5, 60];
    let (mean, low, high) = score(&pairs);
    assert!(low < mean && mean < high, "{low} {mean} {high}");
    let (other, other_low, other_high) = score(&[60, 5, 100, 5, 20]);
    assert!((mean + other - 1.0).abs() < 1e-9);
    assert!((low + other_high - 1.0).abs() < 1e-9 && (high + other_low - 1.0).abs() < 1e-9);
    let (_, low, high) = score(&[0, 0, 190, 0, 0]);
    let (_, swinging_low, swinging_high) = score(&[95, 0, 0, 0, 95]);
    assert!(high - low < swinging_high - swinging_low, "pairs that always split say more than pairs that swing");
}

#[test]
#[ignore = "a measurement, not a check"]
fn opponents_by_strength() {
    let number = |name: &str, default: u64| {
        env::var(name).map_or(default, |text| text.parse().unwrap_or_else(|_| panic!("{name} is a number")))
    };
    let name = env::var("PLAY_STRENGTH_FORMAT").unwrap_or_else(|_| "gen9randomdoublesbattle".into());
    let matches = env::var("PLAY_STRENGTH_MATCHES").unwrap_or_else(|_| "heuristic:random heuristic:max-power".into());
    let count = number("PLAY_STRENGTH_PAIRS", 100);
    let base = number("PLAY_STRENGTH_SEED", 0);
    let threads = number("PLAY_STRENGTH_THREADS", thread::available_parallelism().map_or(1, usize::from) as u64);
    let folder = env::var("PLAY_STRENGTH_RECEIPTS").ok();
    let format = Format::by_id(&name).expect("a known format");
    let generator = TeamGenerator::new(&format, Mode::Sets).expect("a team generator");
    for pair in matches.split_whitespace() {
        let (first, second) = pair.split_once(':').expect("two opponents");
        let entrants = [first, second].map(|entrant| Entrant::new(entrant, &name));
        let next = AtomicU64::new(0);
        let work = || {
            let mut rows = Vec::new();
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                if at >= count {
                    return rows;
                }
                let seed = episode_seed(base, at);
                rows.push((at, (seed, play(&entrants, &format, &generator, seed))));
            }
        };
        let mut rows: Vec<(u64, (u64, [Game; 2]))> = thread::scope(|scope| {
            let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
            workers.into_iter().flat_map(|worker| worker.join().expect("no game panicked")).collect()
        });
        rows.sort_by_key(|row| row.0);
        let rows: Vec<(u64, [Game; 2])> = rows.into_iter().map(|row| row.1).collect();

        let mut pairs: Pairs = [0; 5];
        for (_, games) in &rows {
            pairs[games[0].points + games[1].points] += 1;
        }
        let (mean, low, high) = score(&pairs);
        println!("{name} {pair} seed {base}: {mean:.3} [{low:.3}, {high:.3}], {count} pairs {pairs:?}");
        for (who, entrant) in entrants.iter().enumerate() {
            let played = || rows.iter().flat_map(|(_, games)| games).map(|game| &game.played[who]);
            let mut times: Vec<Duration> = played().flat_map(|played| played.times.iter().copied()).collect();
            times.sort();
            let at = |share: f64| milliseconds(times[((times.len() - 1) as f64 * share) as usize]);
            let cpu = milliseconds(played().map(|played| played.cpu).sum()) / times.len() as f64;
            println!(
                "  {}: {} decisions, {cpu:.2} ms CPU each, median {:.2} ms, p95 {:.2} ms, p99 {:.2} ms, longest {:.2} ms",
                entrant.name, times.len(), at(0.5), at(0.95), at(0.99), at(1.0),
            );
            if let Some(budget) = entrant.budget {
                let over = times.iter().filter(|time| **time > budget).count();
                println!("    {over} over the budget, by {:.2} ms at most", at(1.0) - milliseconds(budget));
            }
        }
        if let Some(folder) = &folder {
            let header = format!(
                "# play {} pikapro {DONOR_REV} format {name} match {pair} seed {base} pairs {count} threads {threads}",
                env!("PORYGON_PLAY_REVISION"),
            );
            fs::create_dir_all(folder).expect("a folder for receipts");
            let file = format!("{name}-{first}-{second}-{base}");
            for (kind, text) in ["pairs", "games"].into_iter().zip(receipts(&header, &entrants, &rows)) {
                fs::write(Path::new(folder).join(format!("{file}.{kind}.tsv")), text).expect("a written receipt");
            }
        }
    }
}
