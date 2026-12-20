//! Bounded experimental paired runs. No result is independently qualified.
use super::{DONOR, FORMAT, Fail, MAX_REQUESTS, ORACLE, run_with_policy_sides, teams};
use pikapro::{BattleResult, SideId, Team};

const MAX_PAIRS: u16 = 32;
const MAX_WORKERS: u16 = 8;

#[derive(Clone, Copy)]
struct Spec {
    first_seed: u16,
    pairs: u16,
    workers: u16,
}

impl Spec {
    fn parse(first_seed: &str, pairs: &str, workers: &str) -> Fail<Self> {
        fn number(text: &str, label: &str) -> Fail<u16> {
            if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(format!("{label} must be an unsigned decimal integer"));
            }
            text.parse().map_err(|_| format!("{label} exceeds 65535"))
        }
        let first_seed = number(first_seed, "first seed")?;
        let pairs = number(pairs, "pairs")?;
        let workers = number(workers, "workers")?;
        if !(1..=MAX_PAIRS).contains(&pairs) {
            return Err(format!("pairs must be 1..={MAX_PAIRS}"));
        }
        let max_workers = MAX_WORKERS.min(pairs);
        if !(1..=max_workers).contains(&workers) {
            return Err(format!("workers must be 1..={max_workers} for this batch"));
        }
        if first_seed.checked_add(pairs - 1).is_none() {
            return Err("seed range exceeds 65535".into());
        }
        Ok(Self { first_seed, pairs, workers })
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Game {
    decisions: usize,
    result: BattleResult,
}

fn play(teams: [Team; 2], seed: u16, policy_sides: [SideId; 2]) -> Fail<Game> {
    let first = run_with_policy_sides(teams.clone(), seed, None, policy_sides)?;
    let replay = run_with_policy_sides(teams, seed, Some(&first.actions), policy_sides)?;
    if first != replay {
        return Err("request or result replay drift".into());
    }
    Ok(Game { decisions: first.actions.len(), result: first.result })
}

fn pair(teams: &[Team; 2], seed: u16) -> Fail<[Game; 2]> {
    let natural = play(teams.clone(), seed, SideId::BOTH)
        .map_err(|err| format!("seed={seed} seats=12: {err}"))?;
    let swapped = play([teams[1].clone(), teams[0].clone()], seed, [SideId::P2, SideId::P1])
        .map_err(|err| format!("seed={seed} seats=21: {err}"))?;
    Ok([natural, swapped])
}

fn run_pairs(spec: Spec, teams: &[Team; 2]) -> Fail<Vec<(u16, [Game; 2])>> {
    let mut rows = std::thread::scope(|scope| -> Fail<Vec<_>> {
        let mut workers = Vec::with_capacity(usize::from(spec.workers));
        for worker in 0..spec.workers {
            let worker = std::thread::Builder::new().spawn_scoped(scope, move || {
                (worker..spec.pairs).step_by(usize::from(spec.workers)).map(|n| {
                    let seed = spec.first_seed + n;
                    (seed, pair(teams, seed))
                }).collect::<Vec<_>>()
            }).map_err(|err| format!("start batch worker: {err}"))?;
            workers.push(worker);
        }
        let mut rows = Vec::with_capacity(usize::from(spec.pairs));
        let mut panicked = false;
        for worker in workers {
            match worker.join() {
                Ok(batch) => rows.extend(batch),
                Err(_) => panicked = true,
            }
        }
        if panicked {
            return Err("batch worker panicked; no completed receipt".into());
        }
        Ok(rows)
    })?;
    rows.sort_unstable_by_key(|(seed, _)| *seed);
    // Earliest failure is independent of scheduling; publish no partial results.
    rows.into_iter().map(|(seed, games)| Ok((seed, games?))).collect()
}

fn receipt(spec: Spec, rows: &[(u16, [Game; 2])]) -> String {
    use std::fmt::Write as _;
    let count = rows.len() * 2;
    let mut output = format!(
        "porygon-paired-v0 status=experimental qualified=0 experimental_completed={count} format={FORMAT} donor={DONOR} oracle_candidate={ORACLE} teams=authored-ou-six-v0 policy=move-biased-v0 request_cap={MAX_REQUESTS} first_seed={} pairs={}\n",
        spec.first_seed, spec.pairs,
    );
    for (seed, games) in rows {
        for (seats, game) in ["12", "21"].into_iter().zip(games) {
            writeln!(output, "seed={seed} seats={seats} decisions={} turns={} outcome={:?} end={:?}", game.decisions, game.result.turns, game.result.winner, game.result.reason).expect("write to String");
        }
    }
    output
}

pub(super) fn command(first_seed: &str, pairs: &str, workers: &str) -> Fail<()> {
    let spec = Spec::parse(first_seed, pairs, workers)?;
    let rows = run_pairs(spec, &teams()?)?;
    print!("{}", receipt(spec, &rows));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_out_of_budget_before_running() {
        for (seed, pairs, workers) in [
            ("65535", "2", "1"), ("0", "0", "1"), ("0", "33", "1"), ("0", "2", "3"),
            ("0", "16", "9"), ("0", "1", "0"), ("1x", "1", "1"), ("+1", "1", "1"),
        ] {
            assert!(Spec::parse(seed, pairs, workers).is_err(), "{seed} {pairs} {workers}");
        }
        assert!(Spec::parse("65535", "1", "1").is_ok());
        assert!(Spec::parse("65504", "32", "8").is_ok());
    }

    #[test]
    fn genuine_pairs_are_worker_and_partition_invariant() {
        let teams = teams().unwrap();
        let one = Spec::parse("4", "3", "1").unwrap();
        let many = Spec { workers: 3, ..one };
        let single = run_pairs(one, &teams).unwrap();
        let parallel = run_pairs(many, &teams).unwrap();
        assert_eq!(single, parallel);
        assert_eq!(receipt(one, &single), receipt(many, &parallel));
        let second = run_pairs(Spec::parse("5", "2", "2").unwrap(), &teams).unwrap();
        assert_eq!(&single[1..], second.as_slice());
        let witness = run_with_policy_sides(teams.clone(), 4, None, SideId::BOTH).unwrap();
        assert_eq!(single[0].1[0].result, witness.result);
        assert_eq!(single[0].1[0].decisions, witness.actions.len());
        assert!(parallel.iter().all(|(_, row)| row.iter().all(|game| game.decisions > 0)));
        let output = receipt(many, &parallel);
        assert!(output.starts_with("porygon-paired-v0 status=experimental qualified=0 experimental_completed=6 "));
        let rows = output.lines().skip(1).map(|line| line.split(" decisions=").next().unwrap()).collect::<Vec<_>>();
        assert_eq!(rows, ["seed=4 seats=12", "seed=4 seats=21", "seed=5 seats=12", "seed=5 seats=21", "seed=6 seats=12", "seed=6 seats=21"]);
    }
}
