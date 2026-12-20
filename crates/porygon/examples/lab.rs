use std::{env, fs, path::Path, process::Command};
use pikapro::SideId;
use porygon::{Manifest, Outcome, Shard, contract::match_id, shard::hex, teams::OPPONENT_MASK};

fn receipt(dir: &Path, first: u64, count: u64) -> Result<(String, String, Vec<f64>), String> {
    let text = fs::read_to_string(dir.join("pairs.tsv")).map_err(|e| e.to_string())?;
    let mut lines = text.lines();
    let fields: Vec<_> = lines.next().ok_or("missing header")?.split('\t').collect();
    let ["experimental-pairs-1", id, policy, opponent] = fields.as_slice() else { return Err("invalid header".into()); };
    let manifest = |label| Manifest::gen9ou("pikapro-teams:sets", label);
    if *id != hex(&manifest(format!("{policy}/{opponent}")).hash()) || lines.next() != Some("seed\tA_as_p1\tA_as_p2") { return Err("invalid manifest or columns".into()); }
    let roles = SideId::BOTH.map(|s| manifest(format!("{policy}/{opponent}/{s:?}")));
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
    Ok((policy.to_string(), opponent.to_string(), scores))
}

fn evidence(xs: &[f64], sign: f64) -> f64 {
    let logs: Vec<f64> = (1..100).map(|k| xs.iter().map(|x| (sign * x * k as f64 / 100.).ln_1p()).sum()).collect();
    let max = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    max + (logs.iter().map(|v| (v-max).exp()).sum::<f64>() / 99.).ln()
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [a,b,opponent,budget,cap,start,block,blocks,root] = args.as_slice() else { return Err("usage: lab POLICY POLICY OPPONENT SAMPLE_MS CAP_MS START BLOCK_SIZE BLOCKS OUT (native policies and opponents only)".into()); };
    let policies = ["random", "heuristic", "search", "guided", "mixed", "uct"];
    if !policies.contains(&a.as_str()) || !policies.contains(&b.as_str()) || a == b || !["simple", "heuristic", "search"].contains(&opponent.as_str()) { return Err("unsupported policy or opponent".into()); }
    let first: u64 = start.parse().map_err(|_| "bad start")?;
    let size: u64 = block.parse().map_err(|_| "bad block")?;
    let count: u64 = blocks.parse().map_err(|_| "bad blocks")?;
    let end = first.checked_add(size.checked_mul(count).ok_or("overflow")?).ok_or("overflow")?;
    if size == 0 || size > 10000 || count == 0 || !(1..=1000).contains(&budget.parse::<u32>().map_err(|_| "bad budget")?) || cap.parse::<u64>().is_err() { return Err("bad schedule".into()); }
    if (first..end).any(|s| { let t = s ^ OPPONENT_MASK; t >= first && t < end }) { return Err("mirrored seeds".into()); }
    let root = Path::new(root);
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let arena = exe.with_file_name("arena");
    let porygon = exe.parent().and_then(Path::parent).ok_or("bad executable path")?.join("porygon");
    let config = args[..8].join("\n");
    if !root.exists() {
        fs::create_dir(root).map_err(|e| e.to_string())?;
        fs::copy(&exe, root.join("lab")).map_err(|e| e.to_string())?;
        fs::copy(&arena, root.join("arena")).map_err(|e| e.to_string())?;
        fs::copy(&porygon, root.join("porygon")).map_err(|e| e.to_string())?;
        fs::write(root.join("config"), &config).map_err(|e| e.to_string())?;
    }
    if fs::read(&exe).map_err(|e| e.to_string())? != fs::read(root.join("lab")).map_err(|e| e.to_string())? || fs::read_to_string(root.join("config")).map_err(|e| e.to_string())? != config || fs::read(&arena).map_err(|e| e.to_string())? != fs::read(root.join("arena")).map_err(|e| e.to_string())? || fs::read(&porygon).map_err(|e| e.to_string())? != fs::read(root.join("porygon")).map_err(|e| e.to_string())? { return Err("frozen inputs changed".into()); }
    let mut all = Vec::new();
    let mut identities: Option<((String,String),(String,String))> = None;
    let mut sums = [0., 0.];
    for i in 0..count {
        let seed = first + i * size;
        let mut results = Vec::new();
        for (j, policy) in [a,b].into_iter().enumerate() {
            let dir = root.join(format!("{i}-{j}"));
            if !dir.exists() {
                let status = Command::new(root.join("arena")).args([policy,opponent,budget,cap,&seed.to_string(),block]).arg(&dir).status().map_err(|e| e.to_string())?;
                if !status.success() { return Err(format!("arena failed: {status}")); }
            }
            let status = Command::new(root.join("porygon")).arg("verify").arg(&dir).status().map_err(|e| e.to_string())?;
            if !status.success() { return Err(format!("verify failed: {status}")); }
            results.push(receipt(&dir, seed, size)?);
        }
        let expected = |p: &str| match p { "random" => "random-v0".to_string(), "heuristic" => "heuristic-v2".to_string(), "search" => "search-duel-v1".to_string(), x => x.to_string() };
        if results[0].0 != expected(a) || results[1].0 != expected(b) { return Err("wrong policy".into()); }
        let ids = ((results[0].0.clone(),results[0].1.clone()),(results[1].0.clone(),results[1].1.clone()));
        if ids.0.1 != ids.1.1 || identities.as_ref().is_some_and(|v| *v != ids) { return Err("mixed identities".into()); }
        identities = Some(ids);
        for (&x,&y) in results[0].2.iter().zip(&results[1].2) { sums[0] += x; sums[1] += y; all.push(x-y); }
        println!("pairs={} score_a={:.6} score_b={:.6} delta={:.6} log_e_positive={:.6} log_e_negative={:.6}", all.len(), sums[0]/all.len() as f64, sums[1]/all.len() as f64, (sums[0]-sums[1])/all.len() as f64, evidence(&all,1.), evidence(&all,-1.));
    }
    Ok(())
}
fn main() -> Result<(), String> { run() }

#[test]
fn betting_direction() {
    let xs = vec![1.; 100];
    assert!(evidence(&xs, 1.) > 10.);
    assert!(evidence(&xs, -1.) < 0.);
    assert!(evidence(&[0.; 5], 1.).abs() < 1e-12);
}
#[test]
fn rejects_missing_receipt() { assert!(receipt(Path::new("nonexistent-lab-test"), 0, 1).is_err()); }
