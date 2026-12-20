use std::process::ExitCode;

use porygon::{
    agents::{Heuristic, Knowledge, KnowledgeTable, Random},
    contract::{Manifest, Outcome, stream_seed, Stream},
    engine::{play_verified, Runner},
    search::Search,
    shard::Shard,
    teams::Teams,
};

fn parse_u64(text: &str, label: &str) -> Result<u64, String> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("{label} must be an unsigned decimal integer"));
    }
    text.parse().map_err(|_| format!("{label} exceeds u64"))
}

fn agent_by_name(name: &str) -> Result<Box<dyn porygon::agent::Agent>, String> {
    match name {
        "random" => Ok(Box::new(Random)),
        "heuristic" => Ok(Box::new(Heuristic)),
        "search" => Ok(Box::new(Search::default())),
        other if let Some(spec) = other.strip_prefix("search:") => {
            let mut parts = spec.split(',');
            let branch: usize = parts.next().and_then(|v| v.parse().ok()).ok_or("search:<branch>,<horizon>")?;
            let horizon: u32 = parts.next().and_then(|v| v.parse().ok()).ok_or("search:<branch>,<horizon>")?;
            if !(1..=4).contains(&branch) || !(1..=16).contains(&horizon) || parts.next().is_some() {
                return Err("search requires branch 1..=4 and horizon 1..=16".into());
            }
            Ok(Box::new(Search { branch, horizon }))
        }
        "knowledge" => Ok(Box::new(Knowledge::default())),
        other if let Some(path) = other.strip_prefix("knowledge:") => {
            let text = std::fs::read_to_string(path).map_err(|e| format!("knowledge table {path}: {e}"))?;
            let mut rows = Vec::new();
            // {"rows":[[a,d,seen,kos,dmg],...]} — parse the inner arrays.
            for chunk in text.split("]]").next().into_iter().flat_map(|s| s.split("],")) {
                let chunk = chunk.trim().trim_start_matches("{\"rows\":[[");
                if chunk.is_empty() {
                    continue;
                }
                let nums: Vec<u32> = chunk
                    .split(',')
                    .filter_map(|n| n.trim().parse().ok())
                    .collect();
                if nums.len() == 5 {
                    rows.push((nums[0] as u8, nums[1] as u8, nums[2], nums[3], nums[4]));
                }
            }
            if rows.is_empty() {
                return Err(format!("knowledge table {path}: no rows"));
            }
            Ok(Box::new(Knowledge { table: KnowledgeTable::from_rows(rows) }))
        }
        other => Err(format!("unknown agent {other:?}; expected random, heuristic, or knowledge[:FILE]")),
    }
}

fn team_source(mode: &str) -> Result<Teams, String> {
    match mode {
        "sets" => Teams::gen9ou_sets(),
        "uniform" => Teams::gen9ou_uniform(),
        other => Err(format!("unknown team mode {other:?}; expected sets or uniform")),
    }
}

fn cmd_gen_teams(first_seed: &str, count: &str, dir: &str) -> Result<(), String> {
    let first = parse_u64(first_seed, "first seed")?;
    let count = parse_u64(count, "count")?;
    if count == 0 || count > 10_000 {
        return Err("count must be 1..=10000".into());
    }
    let source = Teams::gen9ou_sets()?;
    std::fs::create_dir_all(dir).map_err(|e| format!("mkdir: {e}"))?;
    for i in 0..count {
        let seed = first.checked_add(i).ok_or("seed overflow")?;
        let team = source.generate(seed)?;
        let text = porygon::teams::export_team(&team);
        let path = std::path::Path::new(dir).join(format!("team-{seed}.txt"));
        std::fs::write(&path, text).map_err(|e| format!("write {}: {e}", path.display()))?;
    }
    println!("generated {count} teams in {dir}");
    Ok(())
}

fn cmd_play(seed: &str, mode: &str, policy: &str, dir: &str) -> Result<(), String> {
    let match_seed = parse_u64(seed, "seed")?;
    let source = team_source(mode)?;
    let agent = agent_by_name(policy)?;
    let manifest = Manifest::gen9ou(format!("pikapro-teams:{mode}"), policy_identity(policy, agent.as_ref()));
    let t1 = source.generate(stream_seed(match_seed, Stream::Teams))?;
    let t2 = source.generate(stream_seed(match_seed ^ 0x5eed, Stream::Teams))?;
    let runner = Runner::new([agent.as_ref(), agent.as_ref()]);
    let record = play_verified(&runner, [t1, t2], match_seed)?;
    let shard = Shard::new(&manifest, match_seed, false, record.outcome, record.turns, record.decisions);
    let path = shard.write_atomic(std::path::Path::new(dir))?;
    println!("match {} -> {}", shard.match_id, path.display());
    Ok(())
}

fn policy_identity(spec: &str, agent: &dyn porygon::agent::Agent) -> String {
    if spec.starts_with("search:") {
        format!("{}-{spec}", agent.name())
    } else {
        agent.name().into()
    }
}

fn cmd_batch(first_seed: &str, count: &str, workers: &str, policy: &str, dir: &str) -> Result<(), String> {
    let first = parse_u64(first_seed, "first seed")?;
    let count = parse_u64(count, "count")?;
    let workers = parse_u64(workers, "workers")?;
    if count == 0 || count > 1_000_000 {
        return Err("count must be 1..=1000000".into());
    }
    if workers == 0 || workers > 64 {
        return Err("workers must be 1..=64".into());
    }
    let source = Teams::gen9ou_sets()?;
    let agent = agent_by_name(policy)?;
    let manifest = Manifest::gen9ou("pikapro-teams:sets", policy_identity(policy, agent.as_ref()));
    let runner = Runner::new([agent.as_ref(), agent.as_ref()]);
    let dir = std::path::Path::new(dir);
    first.checked_add(count - 1).ok_or("seed overflow")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("mkdir: {e}"))?;
    let run = |worker| -> Result<(), String> {
        use porygon::archive::{BLOCK, ensure_block};
        let mut offset = worker * BLOCK;
        while offset < count {
            ensure_block(dir, &manifest, first + offset, BLOCK.min(count - offset), |seed| {
                let t1 = source.generate(stream_seed(seed, Stream::Teams))?;
                let t2 = source.generate(stream_seed(seed ^ 0x5eed, Stream::Teams))?;
                let record = play_verified(&runner, [t1, t2], seed).map_err(|e| format!("seed {seed}: {e}"))?;
                Ok(Shard::new(&manifest, seed, false, record.outcome, record.turns, record.decisions))
            })?;
            offset += workers * BLOCK;
        }
        Ok(())
    };
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers).map(|w| scope.spawn(move || run(w))).collect();
        handles.into_iter().try_for_each(|h| h.join().map_err(|_| "worker panicked".to_string())?)
    })?;
    println!("experimental batch complete: {count} matches in {dir:?}");
    Ok(())
}

#[derive(Default)]
struct Evaluation {
    wins: [u64; 2],
    draws: u64,
    pairs: u64,
}

impl Evaluation {
    fn pair<T: Copy>(&mut self, agents: [T; 2], mut play: impl FnMut([T; 2]) -> Result<Outcome, String>) -> Result<(), String> {
        let mut wins = [0; 2];
        for seats in [[0, 1], [1, 0]] {
            match play(seats.map(|i| agents[i]))? {
                Outcome::P1 => wins[seats[0]] += 1,
                Outcome::P2 => wins[seats[1]] += 1,
                Outcome::Draw => {}
                Outcome::Aborted => return Err("aborted evaluation pair".into()),
            }
        }
        self.pairs += 1;
        self.draws += 2 - wins[0] - wins[1];
        self.wins[0] += wins[0];
        self.wins[1] += wins[1];
        Ok(())
    }

    fn score_interval(&self) -> (f64, f64, f64) {
        let n = self.pairs as f64;
        let score = (self.wins[0] as f64 + 0.5 * self.draws as f64) / (2.0 * n);
        let radius = (40f64.ln() / (2.0 * n)).sqrt();
        (score, (score - radius).max(0.0), (score + radius).min(1.0))
    }
}

fn cmd_eval(a: &str, b: &str, first_seed: &str, count: &str, dir: &str) -> Result<(), String> {
    let first = parse_u64(first_seed, "first seed")?;
    let count = parse_u64(count, "count")?;
    if count == 0 || count > 100_000 {
        return Err("count must be 1..=100000".into());
    }
    let source = Teams::gen9ou_sets()?;
    let agent_a = agent_by_name(a)?;
    let agent_b = agent_by_name(b)?;
    let mut evaluation = Evaluation::default();
    for i in 0..count {
        let seed = first.checked_add(i).ok_or("seed overflow")?;
        let t1 = source.generate(stream_seed(seed, Stream::Teams))?;
        let t2 = source.generate(stream_seed(seed ^ 0x5eed, Stream::Teams))?;
        evaluation.pair([agent_a.as_ref(), agent_b.as_ref()], |agents| {
            let record = play_verified(&Runner::new(agents), [t1.clone(), t2.clone()], seed)?;
            Ok(record.outcome)
        }).map_err(|e| format!("pair {seed}: {e}"))?;
    }
    let [wins_a, wins_b] = evaluation.wins;
    let (mean, low, high) = evaluation.score_interval();
    println!("experimental {a} vs {b}: {wins_a} - {wins_b}, {} draws", evaluation.draws);
    println!("{a} score {mean:.4}, paired Hoeffding 95% [{low:.4}, {high:.4}], {count} pairs from {first}");
    let _ = dir;
    Ok(())
}

fn cmd_kb(shards: &str, mode: &str, out: &str) -> Result<(), String> {
    let rows = porygon::kb::build_from_shards(std::path::Path::new(shards), mode)?;
    let mut json = String::from("{\"rows\":[");
    for (i, (a, d, seen, kos, dmg)) in rows.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        json.push_str(&format!("[{a},{d},{seen},{kos},{dmg}]"));
    }
    json.push_str("]}");
    std::fs::write(out, json).map_err(|e| format!("write {out}: {e}"))?;
    println!("wrote {out}: {} typed aggregates", rows.len());
    Ok(())
}

fn cmd_verify(dir: &str, mode: &str) -> Result<(), String> {
    let source = team_source(mode)?;
    let random = Random;
    let runner = Runner::new([&random, &random]);
    let mut replayed = 0;
    let checked = porygon::archive::visit(std::path::Path::new(dir), |record, sample| {
        if sample {
            let seed = record.match_seed;
            let mut teams = [source.generate(stream_seed(seed, Stream::Teams))?,
                source.generate(stream_seed(seed ^ 0x5eed, Stream::Teams))?];
            if record.swapped {
                teams.swap(0, 1);
            }
            let replay = runner.run(teams, seed, Some(&record.decisions))?;
            if (replay.outcome, replay.turns) != (record.outcome, record.turns) {
                return Err(format!("replay drift at seed {seed}"));
            }
            replayed += 1;
        }
        Ok(())
    })?;
    if checked == 0 {
        return Err("no battle records".into());
    }
    println!("verified {checked} unique records, replayed {replayed} samples");
    Ok(())
}

#[test]
fn scripted_agent_results_follow_seats() {
    for (agents, expected) in [([true, false], [2, 0]), ([false, true], [0, 2])] {
        let mut eval = Evaluation::default();
        eval.pair(agents, |[first, _]| Ok(if first { Outcome::P1 } else { Outcome::P2 })).unwrap();
        assert_eq!(eval.wins, expected);
    }
}

#[test]
fn symmetric_agents_cancel_seat_advantage() {
    let mut eval = Evaluation::default();
    for _ in 0..200 {
        eval.pair([7, 7], |_| Ok(Outcome::P2)).unwrap();
    }
    assert_eq!(eval.wins, [200, 200]);
    let (mean, lo, hi) = eval.score_interval();
    assert_eq!(mean, 0.5);
    assert!((lo - 0.404).abs() < 0.001 && (hi - 0.596).abs() < 0.001);
}

#[test]
fn failed_pair_is_atomic_and_draws_split() {
    let mut eval = Evaluation::default();
    eval.pair([0, 1], |_| Ok(Outcome::Draw)).unwrap();
    assert!(eval.pair([0, 1], |[first, _]| Ok(if first == 0 { Outcome::P1 } else { Outcome::Aborted })).is_err());
    assert_eq!((eval.pairs, eval.draws, eval.wins), (1, 2, [0, 0]));
    assert_eq!(eval.score_interval(), (0.5, 0.0, 1.0));
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [cmd, a, b, c] if cmd == "gen-teams" => cmd_gen_teams(a, b, c),
        [cmd, a, b, c, d] if cmd == "play" => cmd_play(a, b, c, d),
        [cmd, a, b, c, d, e] if cmd == "batch" => cmd_batch(a, b, c, d, e),
        [cmd, a, b, c, d, e] if cmd == "eval" => cmd_eval(a, b, c, d, e),
        [cmd, a] if cmd == "verify" => cmd_verify(a, "sets"),
        [cmd, a, b] if cmd == "verify" => cmd_verify(a, b),
        [cmd, a, b, c] if cmd == "kb" => cmd_kb(a, b, c),
        _ => Err(
            "usage: porygon [gen-teams SEED COUNT DIR | play SEED MODE POLICY DIR | batch FIRST_SEED COUNT WORKERS POLICY DIR | eval A B FIRST_SEED COUNT DIR | verify DIR [MODE] | kb SHARDS MODE OUT]".into(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("porygon: {err}");
            ExitCode::FAILURE
        }
    }
}
