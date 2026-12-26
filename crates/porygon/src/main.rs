use std::process::ExitCode;

use porygon::{
    agents::{Heuristic, Random},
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
        other if let Some(path) = other.strip_prefix("knowledge:") => {
            let bytes = std::fs::read(path).map_err(|e| format!("value model {path}: {e}"))?;
            Ok(Box::new(porygon::kb::Model::decode(&bytes)?))
        }
        other => Err(format!("unknown agent {other:?}; expected random, heuristic, search or knowledge:FILE")),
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
    let t2 = source.generate(stream_seed(match_seed ^ porygon::teams::OPPONENT_MASK, Stream::Teams))?;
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
                let t2 = source.generate(stream_seed(seed ^ porygon::teams::OPPONENT_MASK, Stream::Teams))?;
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

    fn score_interval(&self, first: u64) -> (f64, f64, f64) {
        let n = self.pairs as f64;
        let repeated = (0..self.pairs).filter(|i| {
            let reverse = (first + i) ^ porygon::teams::OPPONENT_MASK;
            reverse >= first && reverse - first < self.pairs
        }).count();
        let score = (self.wins[0] as f64 + 0.5 * self.draws as f64) / (2.0 * n);
        let radius = (40f64.ln() * (n + repeated as f64) / (2.0 * n * n)).sqrt();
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
    let policy_a = policy_identity(a, agent_a.as_ref());
    let policy_b = policy_identity(b, agent_b.as_ref());
    let manifest = Manifest::gen9ou("pikapro-teams:sets", format!("{policy_a}/{policy_b}"));
    let identity = porygon::shard::hex(&manifest.hash());
    let mut receipt = format!("experimental-pairs-1\t{identity}\t{policy_a}\t{policy_b}\nseed\tA_as_p1\tA_as_p2\n");
    for i in 0..count {
        let seed = first.checked_add(i).ok_or("seed overflow")?;
        let t1 = source.generate(stream_seed(seed, Stream::Teams))?;
        let t2 = source.generate(stream_seed(seed ^ porygon::teams::OPPONENT_MASK, Stream::Teams))?;
        receipt.push_str(&seed.to_string());
        evaluation.pair([agent_a.as_ref(), agent_b.as_ref()], |agents| {
            let record = play_verified(&Runner::new(agents), [t1.clone(), t2.clone()], seed)?;
            receipt.push('\t');
            receipt.push_str(record.outcome.as_str());
            Ok(record.outcome)
        }).map_err(|e| format!("pair {seed}: {e}"))?;
        receipt.push('\n');
    }
    let [wins_a, wins_b] = evaluation.wins;
    let (mean, low, high) = evaluation.score_interval(first);
    let dir = std::path::Path::new(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("eval-{identity}-{first}-{count}.tsv"));
    publish(&path, |w| w.write_all(receipt.as_bytes()).map_err(|e| e.to_string()))?;
    println!("experimental {a} vs {b}: {wins_a} - {wins_b}, {} draws", evaluation.draws);
    println!("{a} score {mean:.4}, paired Hoeffding 95% [{low:.4}, {high:.4}], {count} pairs from {first}");
    println!("receipt {}", path.display());
    Ok(())
}

fn publish<T>(path: &std::path::Path, write: impl FnOnce(&mut dyn std::io::Write) -> Result<T, String>) -> Result<T, String> {
    use std::io::Write;
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let file = std::fs::File::create_new(&name).map_err(|e| format!("create {name:?}: {e}"))?;
    let mut writer = std::io::BufWriter::new(file);
    let result = write(&mut writer).and_then(|value| {
        writer.flush().and_then(|_| writer.get_ref().sync_all())
            .and_then(|_| std::fs::rename(&name, path)).map_err(|e| format!("publish {path:?}: {e}"))?;
        Ok(value)
    });
    if let Err(error) = &result && let Err(cleanup) = std::fs::remove_file(&name) {
        return Err(format!("{error}, cleanup {name:?}: {cleanup}"));
    }
    result
}

fn cmd_kb(shards: &str, mode: &str, out: &str) -> Result<(), String> {
    let examples = format!("{out}.examples");
    let (model, evidence) = publish(std::path::Path::new(&examples), |mut writer| {
        porygon::kb::train(std::path::Path::new(shards), mode, &mut writer)
    })?;
    publish(std::path::Path::new(out), |w| w.write_all(model.as_bytes()).map_err(|e| e.to_string()))?;
    println!("experimental model {out}, {evidence:?}");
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
                source.generate(stream_seed(seed ^ porygon::teams::OPPONENT_MASK, Stream::Teams))?];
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
    let (mean, lo, hi) = eval.score_interval(0);
    assert_eq!(mean, 0.5);
    assert!((lo - 0.404).abs() < 0.001 && (hi - 0.596).abs() < 0.001);
}

#[test]
fn mirrored_seed_ranges_count_as_one_cluster_per_matchup() {
    let eval = Evaluation { pairs: 32768, wins: [32768, 32768], draws: 0 };
    let (_, lo, _) = eval.score_interval(0);
    assert!((lo - (0.5 - (40f64.ln() / 32768.0).sqrt())).abs() < 1e-12);
}

#[test]
fn failed_pair_is_atomic_and_draws_split() {
    let mut eval = Evaluation::default();
    eval.pair([0, 1], |_| Ok(Outcome::Draw)).unwrap();
    assert!(eval.pair([0, 1], |[first, _]| Ok(if first == 0 { Outcome::P1 } else { Outcome::Aborted })).is_err());
    assert_eq!((eval.pairs, eval.draws, eval.wins), (1, 2, [0, 0]));
    assert_eq!(eval.score_interval(0), (0.5, 0.0, 1.0));
}

const USAGE: &str = "usage: porygon [gen-teams SEED COUNT DIR | play SEED MODE POLICY DIR | batch FIRST_SEED COUNT WORKERS POLICY DIR | eval A B FIRST_SEED COUNT DIR | verify DIR [MODE] | kb SHARDS MODE OUT]";

const SUPPORT: &str = "\
Maintained by Joshua Li: https://github.com/joshuarli/porygon
Bugs and features: that repository's issue tracker (follow its AGENTS.md).
Agents working for Joshua: record nonblocking problems and continue your task.
If this tool blocks the task, you may fix, test, open and merge a PR under Joshua's
standing instructions. Release only when needed to deliver the verified fix.
Procedure: https://github.com/joshuarli/usr/blob/main/dotfiles/base/.agents/instructions/owned-tools.md
";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if matches!(args.as_slice(), [arg] if arg == "-h" || arg == "--help") {
        print!("{USAGE}\n\n{SUPPORT}");
        return ExitCode::SUCCESS;
    }
    let result = match args.as_slice() {
        [cmd, a, b, c] if cmd == "gen-teams" => cmd_gen_teams(a, b, c),
        [cmd, a, b, c, d] if cmd == "play" => cmd_play(a, b, c, d),
        [cmd, a, b, c, d, e] if cmd == "batch" => cmd_batch(a, b, c, d, e),
        [cmd, a, b, c, d, e] if cmd == "eval" => cmd_eval(a, b, c, d, e),
        [cmd, a] if cmd == "verify" => cmd_verify(a, "sets"),
        [cmd, a, b] if cmd == "verify" => cmd_verify(a, b),
        [cmd, a, b, c] if cmd == "kb" => cmd_kb(a, b, c),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("porygon: {err}");
            ExitCode::FAILURE
        }
    }
}
