//! Mirrored matches between the opponents `make play` offers. The unit is a pair: one battle seed
//! and its two teams, played once each way round. Run by hand:
//! `PLAY_STRENGTH_MATCHES=tactician@250:foresight@250 PLAY_STRENGTH_PAIRS=500 \
//!  cargo test --release --test strength -- --ignored --nocapture`.
//! `id@ms` gives an opponent a time budget; without one its work is fixed and its games repeat.
//! `poke-env`, `showdown-brain` and, in Random Battle, `foul-play-MS` are independently written
//! opponents; see `support/rival.rs`.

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
use pikapro::Seed;
use pikapro::SideId;
use pikapro_protocol::choice::format_choice;
use pikapro_rl::baselines::SimpleHeuristicsPolicy;
use pikapro_rl::env::episode_seed;
use pikapro_rl::eval;
use pikapro_rl::policy::Policy;
use pikapro_rl::teams;
use pikapro_teams::Mode;
use pikapro_teams::TeamGenerator;
use pikapro_teams::random_battle::RandomBattle;
use pikapro_view::HpReport;
use pikapro_view::PlayerView;
use porygon::contract::DONOR_REV;
use porygon::contract::Outcome;
use porygon_play::agents::AgentKind;
use porygon_play::agents::SeatedAgent;
use porygon_play::planner::Effort;
use porygon_play::planner::Planner;
use porygon_play::planner::Style;
use porygon_play::seeds::MatchSeed;
use porygon_play::session::Session;
use porygon_play::session::Setup;
use porygon_play::session::SubmitError;
use rival::Rival;
use rival::RivalKind;

#[path = "../../crates/porygon/examples/arena/interval.rs"]
mod interval;
#[path = "support/rival.rs"]
mod rival;

/// Refusals of one request before an outside opponent's choice is left to the battle.
const REFUSALS: usize = 4;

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

enum Player {
    Own(Arc<dyn Policy>),
    Outside(RivalKind),
}

struct Entrant {
    name: String,
    budget: Option<Duration>,
    player: Player,
}

fn planner(style: Style, format: &str, budget: Option<Duration>) -> Planner {
    let dex = Format::by_id(format).expect("a known format").dex;
    let teams = RandomBattle::for_format(format).expect("a team generator");
    let fallback = SimpleHeuristicsPolicy::new().with_setup_moves().with_request_tera_type();
    Planner::new(dex, teams, Arc::new(fallback), budget.unwrap_or(Duration::MAX), style)
}

impl Entrant {
    fn new(name: &str, format: &str) -> Self {
        let (id, budget) = name.split_once('@').map_or((name, None), |(id, budget)| {
            (id, Some(Duration::from_millis(budget.parse().expect("a budget in milliseconds"))))
        });
        let player = if let Some(spec) = id.strip_prefix("trial_") {
            let (blend, spec) = match spec.strip_prefix("trust").and_then(|rest| rest.split_once('_')) {
                Some((percent, rest)) => (Some(percent.parse::<f32>().expect("a percentage") / 100.0), rest),
                None => (None, spec),
            };
            let (late, spec) = spec.strip_prefix("late_").map_or((false, spec), |rest| (true, rest));
            let (style, trust, spec) = if let Some(rest) = spec.strip_prefix("mm0_") {
                (Style::Mastermind, Some(0.0), rest)
            } else if let Some(rest) = spec.strip_prefix("mm_") {
                (Style::Mastermind, None, rest)
            } else if let Some(rest) = spec.strip_prefix("st_") {
                (Style::Strategist, None, rest)
            } else {
                (Style::Strategist, None, spec)
            };
            let mut planner = planner(style, format, budget)
            .with_effort(Effort::parse(spec).expect("valid trial effort"));
            if let Some(trust) = blend.or(trust) {
                planner = planner.with_later_trust(trust);
            }
            if late {
                planner = planner.with_later_from(1);
            }
            Player::Own(Arc::new(planner))
        } else if id == "mastermind" {
            Player::Own(Arc::new(planner(Style::Mastermind, format, budget)))
        } else if let Some(kind) = RivalKind::from_id(id) {
            assert!(budget.is_none(), "{id} takes no budget");
            Player::Outside(kind)
        } else {
            let kind = AgentKind::from_id(id).expect("a known opponent");
            assert!(budget.is_none() || kind.takes_budget(), "{id} takes no budget");
            Player::Own(kind.policy(format, budget.unwrap_or(Duration::MAX)).expect("the opponent plays the format"))
        };
        Self { name: name.into(), budget, player }
    }
}

/// What one player did in one game.
#[derive(Debug, Default)]
struct Played {
    times: Vec<Duration>,
    cpu: Duration,
    choices: String,
    refused: usize,
    /// Requests an outside opponent never answered legally, so that the battle chose.
    defaulted: usize,
    random: usize,
}

impl Played {
    fn record(&mut self, taken: Duration, cpu: Duration, choice: &str) {
        self.times.push(taken);
        self.cpu += cpu;
        if !self.choices.is_empty() {
            self.choices.push(';');
        }
        self.choices.push_str(choice);
    }
}

#[derive(Debug)]
struct Seat {
    policy: Arc<dyn Policy>,
    played: Mutex<Played>,
}

impl Seat {
    fn new(policy: &Arc<dyn Policy>) -> Self {
        Self { policy: Arc::clone(policy), played: Mutex::default() }
    }
}

impl Policy for Seat {
    fn choose(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Choice {
        let (start, cpu) = (Instant::now(), thread_time());
        let choice = self.policy.choose(view, legal, rng);
        let (taken, cpu) = (start.elapsed(), thread_time() - cpu);
        assert!(legal.is_legal(&choice), "{choice:?} is not legal");
        let text = format_choice(&choice, view.own.active.len());
        self.played.lock().expect("no timed choice panicked").record(taken, cpu, &text);
        choice
    }
}

/// One game: half points for the first entrant, turns, and what each entrant did.
struct Game {
    points: usize,
    turns: u16,
    played: [Played; 2],
}

fn play(policies: [&Arc<dyn Policy>; 2], format: &Format, generator: &TeamGenerator, seed: u64) -> [Game; 2] {
    let sheets = teams::pair(generator, seed).expect("two teams");
    let teams = [&sheets[0].team, &sheets[1].team];
    [[0, 1], [1, 0]].map(|seats| {
        let options = BattleOptions::new(Seed::fast(seed));
        let mut battle = Battle::new(format.clone(), teams.map(Clone::clone), options).expect("a battle");
        let players = seats.map(|at| Seat::new(policies[at]));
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

/// A player that reads its own channel.
enum Listener<'a> {
    Own { agent: Box<SeatedAgent>, seat: Arc<Seat> },
    Outside { rival: &'a mut Rival, played: Played, refusals: usize },
}

impl Listener<'_> {
    fn read(&mut self, lines: &[String]) -> Option<String> {
        match self {
            Self::Own { agent, .. } => agent.read(lines).expect("a readable channel"),
            Self::Outside { rival, played, refusals } => {
                let start = Instant::now();
                let answer = rival.read(lines);
                played.random += answer.random;
                let cpu = answer.cpu();
                let choice = answer.choice?;
                played.record(start.elapsed(), cpu, &choice);
                if *refusals < REFUSALS {
                    return Some(choice);
                }
                played.defaulted += 1;
                Some("default".into())
            }
        }
    }

    fn accepted(&mut self) {
        if let Self::Outside { refusals, .. } = self {
            *refusals = 0;
        }
    }

    fn refused(&mut self) {
        match self {
            Self::Own { seat, .. } => seat.played.lock().expect("no timed choice panicked").refused += 1,
            Self::Outside { played, refusals, .. } => {
                played.refused += 1;
                *refusals += 1;
                assert!(*refusals <= REFUSALS, "the battle refused its own default");
            }
        }
    }

    fn into_played(self) -> Played {
        match self {
            Self::Own { seat, .. } => std::mem::take(&mut seat.played.lock().expect("no timed choice panicked")),
            Self::Outside { played, .. } => played,
        }
    }
}

/// The same pair of games as `play`, with each player reading only its own side's channel.
fn play_by_channel(entrants: &[Entrant; 2], rivals: &mut [Option<Rival>; 2], format: &str, seed: u64) -> [Game; 2] {
    let setup = Setup {
        format: format.into(),
        names: ["One".into(), "Two".into()],
        seeds: MatchSeed(seed).battle_seeds(),
        teams: None,
    };
    [[0, 1], [1, 0]].map(|seats| {
        let mut at = 0;
        let mut listeners = rivals.each_mut().map(|rival| {
            let (entrant, name) = (&entrants[at], &setup.names[seats[at]]);
            let agent_seed = setup.seeds.agent ^ at as u64;
            at += 1;
            match (&entrant.player, rival) {
                (Player::Own(policy), _) => {
                    let seat = Arc::new(Seat::new(policy));
                    let policy = Arc::clone(&seat) as Arc<dyn Policy>;
                    let agent = SeatedAgent::try_new(format, name, policy, agent_seed).expect("a seat");
                    Listener::Own { agent: Box::new(agent), seat }
                }
                (Player::Outside(kind), rival) => {
                    let rival = rival.get_or_insert_with(|| Rival::start(*kind));
                    rival.sit(format, name, agent_seed);
                    Listener::Outside { rival, played: Played::default(), refusals: 0 }
                }
            }
        });
        let (mut session, first) = Session::start(&setup).expect("a battle");
        let mut unread = first.sides.map(|side| side.lines);
        let finished = loop {
            if let Some(finished) = session.finished() {
                break finished;
            }
            let side = SideId::BOTH
                .into_iter()
                .find(|side| !unread[side.index()].is_empty())
                .unwrap_or_else(|| panic!("seed {seed}: the battle waits for a player that has not chosen"));
            let listener = &mut listeners[seats[side.index()]];
            let Some(choice) = listener.read(&std::mem::take(&mut unread[side.index()])) else {
                continue;
            };
            let step = match session.submit(side, &choice) {
                Ok(step) => {
                    listener.accepted();
                    step
                }
                Err(SubmitError::Refused { step, .. }) => {
                    listener.refused();
                    step
                }
                Err(error) => panic!("seed {seed}: {choice}: {error}"),
            };
            for (unread, side) in unread.iter_mut().zip(step.sides) {
                unread.extend(side.lines);
            }
        };
        let first = if seats[0] == 0 { Outcome::P1 } else { Outcome::P2 };
        Game {
            points: if finished.outcome == Outcome::Draw { 1 } else { 2 * usize::from(finished.outcome == first) },
            turns: finished.turns,
            played: listeners.map(Listener::into_played),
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
    let folder = env::var_os("PLAY_STRENGTH_RECEIPTS").map(PathBuf::from);
    assert!(count > 0 && threads > 0, "a match needs pairs and threads");
    let format = Format::by_id(&name).expect("a known format");
    let generator = TeamGenerator::new(&format, Mode::Sets).expect("a team generator");
    for pair in matches.split_whitespace() {
        let (first, second) = pair.split_once(':').expect("two opponents");
        let entrants = [first, second].map(|entrant| Entrant::new(entrant, &name));
        let next = AtomicU64::new(0);
        let work = || {
            let mut rows = Vec::new();
            let mut rivals = [None, None];
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                if at >= count {
                    return rows;
                }
                let seed = episode_seed(base, at);
                let games = match entrants.each_ref().map(|entrant| &entrant.player) {
                    [Player::Own(first), Player::Own(second)] => play([first, second], &format, &generator, seed),
                    _ => play_by_channel(&entrants, &mut rivals, &name, seed),
                };
                rows.push((at, (seed, games)));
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
            if let Player::Outside(_) = entrant.player {
                let sum = |count: fn(&Played) -> usize| played().map(count).sum::<usize>();
                println!(
                    "    {} refused, {} left to the battle, {} drawn at random",
                    sum(|played| played.refused), sum(|played| played.defaulted), sum(|played| played.random),
                );
            }
            if let Some(budget) = entrant.budget {
                let over = times.iter().filter(|time| **time > budget).count();
                let most = milliseconds(times[times.len() - 1].saturating_sub(budget));
                println!("    {over} over the budget, by {most:.2} ms at most");
            }
        }
        if let Some(folder) = &folder {
            let mut header = format!(
                "# play {} pikapro {DONOR_REV} format {name} match {pair} seed {base} pairs {count} threads {threads}",
                env!("PORYGON_PLAY_REVISION"),
            );
            for entrant in &entrants {
                if let Player::Outside(kind) = entrant.player {
                    write!(header, " {}", Rival::start(kind).identity).expect("writing to a string cannot fail");
                }
            }
            fs::create_dir_all(folder).expect("a folder for receipts");
            let file = format!("{name}-{first}-{second}-{base}");
            for (kind, text) in ["pairs", "games"].into_iter().zip(receipts(&header, &entrants, &rows)) {
                let path = folder.join(format!("{file}.{kind}.tsv"));
                let partial = path.with_extension("partial");
                fs::write(&partial, text).expect("a written receipt");
                fs::rename(partial, path).expect("a finished receipt");
            }
        }
    }
}
