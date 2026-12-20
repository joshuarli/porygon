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
            if branch == 0 || horizon == 0 {
                return Err("search branch and horizon must be >= 1".into());
            }
            Ok(Box::new(Search { branch, horizon, ..Search::default() }))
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
    let manifest = Manifest::gen9ou(format!("pikapro-teams:{mode}"), agent.name());
    let t1 = source.generate(stream_seed(match_seed, Stream::Teams))?;
    let t2 = source.generate(stream_seed(match_seed ^ 0x5eed, Stream::Teams))?;
    let runner = Runner::new([agent.as_ref(), agent.as_ref()]);
    let record = play_verified(&runner, [t1, t2], match_seed)?;
    let shard = Shard::new(&manifest, match_seed, false, record.outcome, record.turns, record.decisions);
    let path = shard.write_atomic(std::path::Path::new(dir))?;
    println!("match {} -> {}", shard.match_id, path.display());
    Ok(())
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
    let manifest = Manifest::gen9ou("pikapro-teams:sets", agent.name());
    let agent_ref: &dyn porygon::agent::Agent = agent.as_ref();
    let per_worker: Vec<Result<Vec<Shard>, String>> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        let source_ref = &source;
        let manifest_ref = &manifest;
        for w in 0..workers {
            handles.push(scope.spawn(move || -> Result<Vec<Shard>, String> {
                let mut out = Vec::new();
                let mut i = w;
                while i < count {
                    let seed = first.checked_add(i).ok_or("seed overflow")?;
                    let t1 = source_ref.generate(stream_seed(seed, Stream::Teams))?;
                    let t2 = source_ref.generate(stream_seed(seed ^ 0x5eed, Stream::Teams))?;
                    let runner = Runner::new([agent_ref, agent_ref]);
                    let record = play_verified(&runner, [t1, t2], seed)?;
                    out.push(Shard::new(manifest_ref, seed, false, record.outcome, record.turns, record.decisions));
                    i += workers;
                }
                Ok(out)
            }));
        }
        handles
            .into_iter()
            .map(|h| h.join().map_err(|_| "worker panicked".to_string()))
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut written = 0;
    for worker in per_worker {
        for shard in worker? {
            shard.write_atomic(std::path::Path::new(dir))?;
            written += 1;
        }
    }
    println!("batch complete: {written} matches in {dir}");
    Ok(())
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
    let mut wins_a = 0u64;
    let mut wins_b = 0u64;
    let mut draws = 0u64;
    for i in 0..count {
        let seed = first.checked_add(i).ok_or("seed overflow")?;
        let t1 = source.generate(stream_seed(seed, Stream::Teams))?;
        let t2 = source.generate(stream_seed(seed ^ 0x5eed, Stream::Teams))?;
        // Both orders, so side advantage cancels.
        for (teams, swapped) in [([t1.clone(), t2.clone()], false), ([t2.clone(), t1.clone()], true)] {
            let runner = Runner::new([agent_a.as_ref(), agent_b.as_ref()]);
            let record = play_verified(&runner, teams, seed)?;
            let winner = if swapped {
                match record.outcome {
                    Outcome::P1 => Outcome::P2,
                    Outcome::P2 => Outcome::P1,
                    other => other,
                }
            } else {
                record.outcome
            };
            match winner {
                Outcome::P1 => wins_a += 1,
                Outcome::P2 => wins_b += 1,
                Outcome::Draw | Outcome::Aborted => draws += 1,
            }
        }
    }
    let total = wins_a + wins_b + draws;
    println!("eval {a} vs {b}: {wins_a} - {wins_b} (draws {draws}, total {total})");
    println!("{a} win rate: {:.4} (n={total})", if total > 0 { wins_a as f64 / total as f64 } else { 0.0 });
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

fn cmd_verify(dir: &str) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("read_dir: {e}"))?;
    let mut checked = 0;
    let mut failed = 0;
    for entry in entries {
        let entry = entry.map_err(|e| format!("entry: {e}"))?;
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "shard") {
            match Shard::read(&path) {
                Ok(_) => checked += 1,
                Err(e) => {
                    failed += 1;
                    eprintln!("{}: {e}", path.display());
                }
            }
        }
    }
    println!("verified {checked} shards, {failed} failed");
    if failed > 0 {
        return Err(format!("{failed} shards failed verification"));
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [cmd, a, b, c] if cmd == "gen-teams" => cmd_gen_teams(a, b, c),
        [cmd, a, b, c, d] if cmd == "play" => cmd_play(a, b, c, d),
        [cmd, a, b, c, d, e] if cmd == "batch" => cmd_batch(a, b, c, d, e),
        [cmd, a, b, c, d, e] if cmd == "eval" => cmd_eval(a, b, c, d, e),
        [cmd, a] if cmd == "verify" => cmd_verify(a),
        [cmd, a, b, c] if cmd == "kb" => cmd_kb(a, b, c),
        _ => Err(
            "usage: porygon [gen-teams SEED COUNT DIR | play SEED MODE POLICY DIR | batch FIRST_SEED COUNT WORKERS POLICY DIR | eval A B FIRST_SEED COUNT DIR | verify DIR | kb SHARDS MODE OUT]".into(),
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
