//! Fixed-seed population optimization on paired terminal scores.
use pikapro::{BattleRng, Format, Seed, SideId, Team, data::Stat};
use porygon::{Runner, Teams, agent::Agent, agents::Heuristic, contract::{stream_seed, Stream},
    play_verified, policy::{Policy, Weights, DIM}, teams::OPPONENT_MASK};

const MEMBERS: usize = 24;
const PAIRS: usize = 48;
const EPOCHS: usize = 64;
const START: u64 = 32_768_000;

type Match = (u64, [Team; 2]);

fn batch(source: &Teams, next: &mut u64, size: usize) -> Result<Vec<Match>, String> {
    let mut games = Vec::new();
    while games.len() < size {
        let seed = *next;
        *next += 1;
        if seed >= START + 16384 { return Err("training domain exhausted".into()); }
        let teams = [source.generate(stream_seed(seed, Stream::Teams))?,
            source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?];
        let dex = Format::gen9_ou().dex;
        if teams.iter().all(|t| t.sets.iter().filter(|s|
            dex.species(s.species).base_stats[Stat::Spe] >= 100).count() < 3) {
            games.push((seed, teams));
        }
    }
    Ok(games)
}

fn fitness(candidate: &Policy, opponent: &dyn Agent, games: &[Match]) -> Result<usize, String> {
    let mut points = 0;
    for (seed, teams) in games {
        for side in SideId::BOTH {
            let players: [&dyn Agent; 2] = if side == SideId::P1 {
                [candidate, opponent]
            } else { [opponent, candidate] };
            let game = play_verified(&Runner::new(players), teams.clone(), *seed)
                .map_err(|e| format!("{seed} {side:?} {e}"))?;
            points += match game.winner {
                None => 1,
                Some(s) if s == side => 2,
                _ => 0,
            };
        }
    }
    Ok(points)
}

fn main() -> Result<(), String> {
    let source = Teams::gen9ou_sets()?;
    let mut rng = BattleRng::new(Seed::fast(79193));
    let mut center: Weights = [0.; DIM];
    let mut next = START;
    for epoch in 1..=EPOCHS {
        let games = batch(&source, &mut next, PAIRS)?;
        let champion = Policy::new(center);
        let opponent: &dyn Agent = if epoch % 3 == 1 { &Heuristic } else { &champion };
        let scale = 0.25 / (1. + epoch as f64 / 32.);
        let mut population = Vec::new();
        for _ in 0..MEMBERS/2 {
            let noise: Weights = std::array::from_fn(|_| {
                (f64::from(rng.random(2001)) - 1000.) * scale / 1000.
            });
            for sign in [-1., 1.] {
                population.push(std::array::from_fn(|i| center[i] + sign * noise[i]));
            }
        }
        let mut ranked = std::thread::scope(|scope| {
            let games = &games;
            let jobs: Vec<_> = population.chunks(3).map(|group| scope.spawn(move || {
                group.iter().map(|&w| fitness(&Policy::new(w), opponent, games).map(|s| (s, w)))
                    .collect::<Result<Vec<_>, _>>()
            })).collect();
            let mut results = Vec::new();
            for job in jobs { results.extend(job.join().map_err(|_| "worker panic")??); }
            Ok::<_, String>(results)
        })?;
        ranked.sort_by_key(|r| std::cmp::Reverse(r.0));
        center = std::array::from_fn(|i| ranked[..6].iter().map(|r| r.1[i]).sum::<f64>() / 6.);
        eprintln!("epoch {epoch} next {next} best {}/{}", ranked[0].0, PAIRS * 4);
        println!("{} {}", Policy::new(center).name(), center.map(|x| x.to_string()).join(" "));
    }
    Ok(())
}

#[test]
fn zero_weights_preserve_both_seats_and_tapes() {
    let source = Teams::gen9ou_sets().unwrap();
    let games = batch(&source, &mut START.clone(), 12).unwrap();
    let zero = Policy::new([0.; DIM]);
    for (seed, teams) in &games {
        let run = |p: &dyn Agent| Runner::new([p, p]).run(teams.clone(), *seed, None).unwrap();
        assert_eq!(run(&zero), run(&Heuristic));
    }
    assert_eq!(fitness(&zero, &Heuristic, &games).unwrap(), 2 * games.len());
}
