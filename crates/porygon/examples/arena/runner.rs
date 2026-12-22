use porygon::{Outcome, Shard, contract::match_id};
use std::{fs, path::Path, process::Command};

pub(super) type ResultBox<T> = Result<T, Box<dyn std::error::Error>>;

pub(super) fn receipt(dir: &Path, first: u64, count: u64, expected: &str) -> Result<Vec<f64>, String> {
    let text = fs::read_to_string(dir.join("pairs.tsv")).map_err(|e| e.to_string())?;
    let mut lines = text.lines();
    let fields: Vec<_> = lines.next().ok_or("missing header")?.split('\t').collect();
    let ["experimental-pairs-1", id, policy, opponent] = fields.as_slice() else { return Err("invalid header".into()); };
    if lines.next() != Some("seed\tA_as_p1\tA_as_p2") { return Err("invalid manifest or columns".into()); }
    if *id != expected { return Err("unexpected match configuration".into()); }
    let roles = porygon::shard::recorded_seats(&format!("{policy}/{opponent}"),id)?;
    let mut scores = Vec::new();
    for seed in first..first.checked_add(count).ok_or("overflow")? {
        let mut row = lines.next().ok_or("missing pair")?.split('\t');
        if row.next() != Some(&seed.to_string()) { return Err("wrong seed".into()); }
        let mut score = 0.;
        for (i, seat) in [Outcome::P1, Outcome::P2].into_iter().enumerate() {
            let key = match_id(&roles[i], seed, false);
            let shard = Shard::read(&dir.join(format!("{key}.shard")))?;
            if shard.match_id != key || row.next() != Some(shard.outcome.as_str()) { return Err("receipt mismatch".into()); }
            score += match shard.outcome { Outcome::Draw => 0.25, Outcome::P1 | Outcome::P2 => if shard.outcome == seat { 0.5 } else { 0. }, Outcome::Aborted => return Err("aborted".into()) };
        }
        if row.next().is_some() { return Err("extra seat".into()); }
        scores.push(score);
    }
    if lines.next().is_some() { return Err("extra pair".into()); }
    Ok(scores)
}

pub(super) fn publish(path: &Path, contents: &[u8]) -> ResultBox<()> {
    if !path.try_exists()? {
        let tmp = path.with_extension(format!("{}-{}.tmp", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
        fs::write(&tmp, contents)?;
        let result = fs::hard_link(&tmp, path);
        fs::remove_file(tmp)?;
        if let Err(e) = result && e.kind() != std::io::ErrorKind::AlreadyExists { return Err(e.into()); }
    }
    if fs::read(path)? != contents { return Err(format!("frozen input changed at {}", path.display()).into()); }
    Ok(())
}

pub(super) fn launch(binary: &Path, policy: &str, identify: bool) -> Command {
    let mut cmd = Command::new(binary);
    if identify { cmd.arg("identify"); }
    if let Some(method) = policy.strip_prefix("projection:") {
        cmd.env("PORYGON_SEARCH", method).arg("projection");
    } else {
        cmd.arg(policy);
    }
    cmd
}
