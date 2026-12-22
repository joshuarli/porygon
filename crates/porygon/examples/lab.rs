use std::{env, fs, path::Path, process::Command};
use porygon::{shard::hex, teams::OPPONENT_MASK};

#[path = "arena/runner.rs"]
mod runner;
use runner::{ResultBox, launch, publish, receipt};

fn evidence(xs: &[f64], sign: f64) -> f64 {
    let logs: Vec<f64> = (1..100).map(|k| xs.iter().map(|x| (sign * x * k as f64 / 100.).ln_1p()).sum()).collect();
    let max = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    max + (logs.iter().map(|v| (v-max).exp()).sum::<f64>() / 99.).ln()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict { Advance, Reject, Inconclusive }

fn round(candidate: &str, control: &str, first: u64, block: &str, count: &str, root: &Path) -> ResultBox<()> {
    if first % 32768 != 0 { return Err("round start must be a multiple of 32768".into()); }
    fs::create_dir_all(root)?;
    let freeze = |policy: &str, name: &str| -> ResultBox<String> {
        if let Some((kind @ ("linear" | "lead" | "exchange" | "student" | "hybrid" | "opponent" | "arbiter" | "preference"), path)) = policy.split_once(':') {
            let snapshot = root.join(name);
            publish(&snapshot, &fs::read(path)?)?;
            return Ok(format!("{kind}:{}", snapshot.to_str().ok_or("invalid path")?));
        }
        if policy.contains(':') && !policy.starts_with("projection:") {
            return Err("unsupported round policy".into());
        }
        Ok(policy.to_owned())
    };
    let a = freeze(candidate, "candidate")?;
    let b = freeze(control, "control")?;
    let mut promote = true;
    let mut record = String::from("development-v1\n");
    for (i, opponent) in ["simple", "search", "heuristic"].iter().enumerate() {
        let seed = first.checked_add(i as u64 * 32768).ok_or("round overflow")?;
        let path = root.join(opponent);
        let argv = [a.clone(), b.clone(), opponent.to_string(), "1".into(), "250".into(),
            seed.to_string(), block.to_string(), count.to_string(), path.to_str().ok_or("invalid path")?.into()];
        println!("opponent={opponent}");
        let verdict = screen(&argv)?;
        promote &= verdict == Verdict::Advance;
        record.push_str(&format!("{opponent} {verdict:?} {}", fs::read_to_string(path.join("config"))?));
    }
    let winner = if promote { &a } else { &b };
    record.push_str(&format!("incumbent {winner}\n"));
    publish(&root.join("development"), record.as_bytes())?;
    println!("development incumbent {winner}");
    Ok(())
}

fn main() -> ResultBox<()> {
    let args: Vec<String> = env::args_os().skip(1).map(|s|
        s.into_string().map_err(|_| "arguments must be UTF-8")).collect::<Result<_,_>>()?;
    if args.is_empty() || args.iter().any(|s| matches!(s.as_str(), "-h" | "--help")) {
        println!("lab CANDIDATE CONTROL OPPONENT SAMPLE_MS CAP_MS FIRST PAIRS_PER_BLOCK BLOCKS OUT
lab round CANDIDATE CONTROL FIRST PAIRS_PER_BLOCK BLOCKS OUT
Run alternating paired arena blocks. Use the same arguments to resume.
A round uses simple, search and heuristic on disjoint 32768-seed domains.
Example: lab round heuristic random 72089600 32 4 calibration
Example: lab guided-rescue guided simple 1 250 58982400 32 4 development
Example: lab projection:race projection:visits simple 1 250 258867200 2 2 probe
For projection:POLICY set PORYGON_SEARCH_BIN to the standalone porygon-search executable.
Use arena --help for policy and budget choices. Each screen stops at evidence 40
in either direction or after the final block. A round advances the candidate in
its local population only when all three tests pass. External qualification is separate.");
        return Ok(());
    }
    if let [mode, a, b, first, block, count, root] = args.as_slice() && mode == "round" {
        return round(a, b, first.parse()?, block, count, Path::new(root));
    }
    screen(&args)?;
    Ok(())
}

fn screen(args: &[String]) -> ResultBox<Verdict> {
    let [a,b,opponent,budget,cap,start,block,blocks,root] = args else {
        return Err("lab POLICY POLICY OPPONENT SAMPLE_MS CAP_MS START BLOCK_SIZE BLOCKS OUT".into());
    };
    if cap=="adjudicate" {
        return Err("use the window example for adjudication, the lab screen checks only terminal scores".into());
    }
    let first = start.parse::<u64>()?;
    let size = block.parse::<u64>()?;
    let count = blocks.parse::<u64>()?;
    let length = size.checked_mul(count).ok_or("schedule overflow")?;
    if !(1..=10000).contains(&size) || !(1..=16384).contains(&length) {
        return Err("invalid block size or schedule length".into());
    }
    let end = first.checked_add(length).ok_or("seed overflow")?;
    if (first..end).any(|s| (first..end).contains(&(s ^ OPPONENT_MASK))) {
        return Err("mirrored seeds".into());
    }
    let exe = env::current_exe()?;
    let arena = exe.with_file_name("arena");
    let verifier = exe.parent().and_then(Path::parent).ok_or("missing target directory")?.join("porygon");
    let mut hash = porygon::contract::Fnv1a::new();
    for path in [&exe, &arena, &verifier] { hash.write(&fs::read(path)?); }
    let mut binaries = [&arena, &arena];
    let search;
    if [a,b].iter().any(|p| p.starts_with("projection:")) {
        search = fs::canonicalize(env::var_os("PORYGON_SEARCH_BIN").ok_or("set PORYGON_SEARCH_BIN")?)?;
        hash.write(&fs::read(&search)?);
        for (slot, policy) in binaries.iter_mut().zip([a,b]) {
            if policy.starts_with("projection:") { *slot = &search; }
        }
    }
    let mut ids = Vec::new();
    for (binary, policy) in binaries.into_iter().zip([a,b]) {
        let identity = launch(binary, policy, true).args([opponent,budget,cap,start,block,"-"]).output()?;
        if !identity.status.success() { return Err(String::from_utf8_lossy(&identity.stderr).into_owned().into()); }
        let id = String::from_utf8(identity.stdout)?.trim().to_owned();
        porygon::shard::parse_hex32(&id)?;
        ids.push(id);
    }
    if ids[0] == ids[1] { return Err("identical policies".into()); }
    let root = Path::new(root);
    fs::create_dir_all(root)?;
    let config = format!("screen-v1 {} {first} {size} {count} {} {}\n", hex(&hash.digest()), ids[0], ids[1]);
    let manifest = root.join("config");
    let nonce = format!("{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos());
    publish(&manifest, config.as_bytes())?;
    let mut all = Vec::new();
    let mut sums = [0., 0.];
    let threshold = 40_f64.ln();
    for i in 0..count {
        let seed = first + i * size;
        let mut results = [Vec::new(), Vec::new()];
        for j in if i % 2 == 0 { [0,1] } else { [1,0] } {
            let dir = root.join(format!("{i}-{j}"));
            let tmp = root.join(format!(".pending-{nonce}-{i}-{j}"));
            let fresh = !dir.try_exists()?;
            let path = if fresh { &tmp } else { &dir };
            if fresh {
                let status = launch(binaries[j], [a,b][j], false)
                    .args([opponent,budget,cap,&seed.to_string(),block])
                    .arg(path).status()?;
                if !status.success() { return Err(format!("arena failed: {status}").into()); }
            }
            let status = Command::new(&verifier).arg("verify").arg(path).status()?;
            if !status.success() { return Err(format!("verify failed: {status}").into()); }
            results[j] = receipt(path, seed, size, &ids[j])?;
            if fresh { fs::rename(path, &dir)?; }
        }
        for (&x,&y) in results[0].iter().zip(&results[1]) {
            sums[0] += x;
            sums[1] += y;
            all.push(x-y);
        }
        let n = all.len() as f64;
        let (pos, neg) = (evidence(&all, 1.), evidence(&all, -1.));
        println!("pairs={n} score_a={:.6} score_b={:.6} delta={:.6} log_e_positive={pos:.6} log_e_negative={neg:.6}",
            sums[0]/n, sums[1]/n, (sums[0]-sums[1])/n);
        if pos >= threshold || neg >= threshold {
            let decision = if pos >= threshold { Verdict::Advance } else { Verdict::Reject };
            println!("{decision:?}");
            return Ok(decision);
        }
    }
    println!("inconclusive");
    Ok(Verdict::Inconclusive)
}

#[test]
fn projection_identity_and_play_select_the_same_method() {
    let bin = Path::new("search");
    for identify in [true, false] {
        let cmd = launch(bin, "projection:race", identify);
        assert_eq!(cmd.get_args().last().unwrap(), "projection");
        assert_eq!(cmd.get_args().len(), 1 + usize::from(identify));
        assert_eq!(cmd.get_envs().collect::<Vec<_>>(),
            [(std::ffi::OsStr::new("PORYGON_SEARCH"), Some(std::ffi::OsStr::new("race")))]);
        let native = launch(bin, "linear:model", identify);
        assert_eq!(native.get_args().last().unwrap(), "linear:model");
        assert_eq!(native.get_envs().count(), 0);
    }
}

#[test]
fn betting_direction() {
    let xs = vec![1.; 100];
    assert!(evidence(&xs, 1.) > 10.);
    assert!(evidence(&xs, -1.) < 0.);
    assert!(evidence(&[0.; 5], 1.).abs() < 1e-12);
}
#[test]
fn validates_seats_and_policy() {
    use pikapro::SideId;
    use porygon::{Manifest, Outcome, Shard};
    let dir = std::env::temp_dir().join(format!("lab-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let hash = hex(&Manifest::gen9ou("pikapro-teams:sets", "A/B").hash());
    let path = dir.join("pairs.tsv");
    let text = format!("experimental-pairs-1\t{hash}\tA\tB\nseed\tA_as_p1\tA_as_p2\n123\tp1\tp2\n");
    fs::write(&path, &text).unwrap();
    for (side, result) in [(SideId::P1, Outcome::P1), (SideId::P2, Outcome::P2)] {
        let role = Manifest::gen9ou("pikapro-teams:sets", format!("A/B/{side:?}"));
        Shard::new(&role, 123, false, result, 1, Vec::new()).write_atomic(&dir).unwrap();
    }
    assert_eq!(receipt(&dir, 123, 1, &hash).unwrap(), [1.]);
    assert!(receipt(&dir, 123, 1, "other").is_err());
    fs::write(&path, text.replace("p1\tp2", "p2\tp1")).unwrap();
    assert!(receipt(&dir, 123, 1, &hash).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn never_rank_adjudicated_games_by_terminal_scores_alone() {
    let args=["a","b","v11:prior","5","adjudicate","1","1","1","out"].map(str::to_string);
    assert!(screen(&args).unwrap_err().to_string().contains("window"));
}
