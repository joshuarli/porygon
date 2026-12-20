//! Pack and independently replay the two predeclared projection windows.
use std::{collections::{HashMap, HashSet}, path::Path};
use pikapro::{SideId, Team};
use porygon::{Manifest, Outcome, Runner, Shard, Teams, agents::Random, archive,
    contract::{Stream, match_id, stream_seed}, shard::hex, teams::OPPONENT_MASK};

struct Trial {
    first: [u64; 2],
    block: u64,
    policy: &'static str,
    id: &'static str,
    factor: f64,
}

const PILOT: Trial = Trial {
    first: [232652800, 235929600],
    block: 24,
    policy: "projection-7810562e51b015d412a86d64c7ec3255d01f8aea23990da0660897609f5af763",
    id: "05dc5ffba9957b4ccd138e9b369110cb670bc95d1e2c100cdc4b0eac88aedec7",
    factor: 40.,
};

const DEEP: Trial = Trial {
    first: [239206400, 242483200],
    block: 40,
    policy: "projection-7810562e51b015d4dc6deaa0a563c519d01f8aea23990da0660897609f5af763",
    id: "1467933aa205b55f0311261530d31b1c9077f9bd2ef5b180d5ca378e0beb4835",
    factor: 80.,
};

const BOUNDED: Trial = Trial {
    first: [245760000, 249036800],
    block: 64,
    policy: "projection-497e5f3a976cfce180dfb9753151a9150e0e282f146d8ec38f0a6e36c6e7961f",
    id: "bf1dea716a01cec8a3ba8882c8bbcc3ef24f55f03e4a9fbe6edd4f77533ed31f",
    factor: 120.,
};

const RIVAL: &str = "fp-v4-0348cd39809c8d54339d2d1cfc2de09b4184ae1c38addb18a4605ce6c9afe3ab-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256-250000000ns-b0e09ba4d764ba26e74269e242a81ff75a8d9de1e7ff97a7462189d162cb3e33";

fn manifests(trial: &Trial) -> Result<[Manifest;2], String> {
    let make = |label| Manifest::gen9ou("pikapro-teams:sets", label);
    let label = format!("{}/{RIVAL}", trial.policy);
    if hex(&make(label.clone()).hash()) != trial.id { return Err("frozen manifest drift".into()); }
    Ok(SideId::BOTH.map(|side| make(format!("{label}/{side:?}"))))
}

fn pack(trial: &Trial, root: &Path, out: &Path, seats: &[Manifest;2]) -> Result<(), String> {
    std::fs::create_dir(out).map_err(|e| e.to_string())?;
    for (window, start) in ["a", "b"].into_iter().zip(trial.first) {
        let mut tapes = Vec::new();
        for i in 0..8 {
            let dir = root.join(format!("{window}{i}"));
            let text = std::fs::read_to_string(dir.join("pairs.tsv")).map_err(|e| format!("{dir:?}: {e}"))?;
            let mut lines = text.lines();
            let header = format!("experimental-pairs-1\t{}\t{}\t{RIVAL}", trial.id, trial.policy);
            if lines.next() != Some(header.as_str()) || lines.next() != Some("seed\tA_as_p1\tA_as_p2") {
                return Err(format!("unexpected receipt {dir:?}"));
            }
            for seed in start+i*trial.block..start+(i+1)*trial.block {
                let mut row = seed.to_string();
                for m in seats {
                    let key = match_id(m, seed, false);
                    let tape = Shard::read(&dir.join(format!("{key}.shard")))?;
                    row.push('\t');
                    row.push_str(tape.outcome.as_str());
                    tapes.push(tape);
                }
                if lines.next() != Some(row.as_str()) { return Err(format!("receipt mismatch {seed}")); }
            }
            if lines.next().is_some() { return Err("extra rows".into()); }
        }
        for (i,m) in seats.iter().enumerate() {
            for j in 0..4 {
                let first = start + 2*j*trial.block;
                archive::ensure_block(out, m, first, 2*trial.block, |seed| Ok(tapes[2*(seed-start) as usize+i].clone()))?;
            }
        }
    }
    Ok(())
}

fn points(outcome: Outcome, seat: SideId) -> Result<f64, String> {
    Ok(match outcome {
        Outcome::P1 => f64::from(seat == SideId::P1),
        Outcome::P2 => f64::from(seat == SideId::P2),
        Outcome::Draw => 0.5,
        Outcome::Aborted => return Err("aborted game".into()),
    })
}

fn roster(team: &Team) -> Vec<pikapro::data::SpeciesId> {
    let mut ids = team.sets.iter().map(|m| m.species).collect::<Vec<_>>();
    ids.sort_unstable();
    ids
}

fn verify(trial: &Trial, dir: &Path, seats: &[Manifest;2]) -> Result<(), String> {
    let pairs = trial.block * 8;
    let mut games = HashMap::new();
    archive::visit(dir, |record, _| {
        if games.len() as u64 >= pairs * 4 { return Err("extra games".into()); }
        games.insert(record.match_id, record.clone());
        Ok(())
    })?;
    let sets = Teams::gen9ou_sets()?;
    let uniform = Teams::gen9ou_uniform()?;
    let draw = |source: &Teams, key| source.generate(stream_seed(key, Stream::Teams));
    let mut seen = HashSet::new();
    for key in 72000..76096 { seen.insert(roster(&sets.generate(key)?)); }
    for (first,n) in [(32768000,4235), (68812800,128), (98304000,128), (134348800,2100),
                      (190054400,2849), (226099200,18), (229376000,48)] {
        for seed in first..first+n {
            for key in [seed, seed ^ OPPONENT_MASK] {
                seen.insert(roster(&draw(&sets,key)?));
                if first == 190054400 { seen.insert(roster(&draw(&uniform,key)?)); }
            }
        }
    }
    for previous in [&PILOT, &DEEP] {
        if previous.first == trial.first { break; }
        for start in previous.first {
            for seed in start..start+8*previous.block {
                for key in [seed, seed ^ OPPONENT_MASK] { seen.insert(roster(&draw(&sets, key)?)); }
            }
        }
    }
    let runner = Runner::new([&Random, &Random]);
    let mut total = 0.;
    let mut pass = true;
    let mut keys = HashSet::new();
    for first in trial.first {
        let mut scores = [0.;2];
        let mut hist = [0;5];
        for seed in first..first+pairs {
            let mut teams = Vec::new();
            for key in [seed, seed ^ OPPONENT_MASK] {
                let team = draw(&sets,key)?;
                if !keys.insert(key) || !seen.insert(roster(&team)) {
                    return Err(format!("overlapping team at {seed}"));
                }
                teams.push(team);
            }
            let mut sum = 0.;
            for side in SideId::BOTH {
                let m = &seats[side.index()];
                let key = match_id(m,seed,false);
                let g = games.remove(&key).ok_or_else(|| format!("missing {seed} {side:?}"))?;
                let played = runner.run([teams[0].clone(), teams[1].clone()], seed, Some(&g.decisions))?;
                if g != Shard::new(m, seed, false, played.outcome, played.turns, played.decisions) {
                    return Err(format!("replay mismatch {seed} {side:?}"));
                }
                let score = points(g.outcome, side)?;
                sum += score;
                scores[side.index()] += score;
            }
            hist[(sum*2.) as usize] += 1;
        }
        let points = scores[0] + scores[1];
        let score = points/(2*pairs) as f64;
        pass &= score >= 0.35;
        total += points;
        println!("first={first} seats={scores:?} pair_histogram={hist:?} score={score:.6}");
    }
    if !games.is_empty() { return Err("unexpected games".into()); }
    let n = (pairs*2) as f64;
    let radius = (trial.factor.ln()/(2.*n)).sqrt();
    let mean = total/(2.*n);
    println!("pairs={n} points={total} score={mean:.6} paired_interval=[{:.6},{:.6}]", mean-radius, mean+radius);
    if !pass || mean-radius <= 0.35 { return Err("v4 score gate not met".into()); }
    Ok(())
}

fn main() -> Result<(), String> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let help = "v4 3k|7k|bounded pack RAW NEW_DIR | v4 3k|7k|bounded verify DIR\nReplay both frozen v4 windows and check the 35% gate. See docs/projection.md.";
    if args.iter().any(|a| a == "--help" || a == "-h") { println!("{help}"); return Ok(()); }
    let trial = match args.first().and_then(|x| x.to_str()) {
        Some("3k") => &PILOT,
        Some("7k") => &DEEP,
        Some("bounded") => &BOUNDED,
        _ => return Err(help.into()),
    };
    let seats = manifests(trial)?;
    match &args[1..] {
        [mode, root, out] if mode == "pack" => {
            pack(trial, Path::new(root), Path::new(out), &seats)?;
            verify(trial, Path::new(out), &seats)
        }
        [mode, dir] if mode == "verify" => verify(trial, Path::new(dir), &seats),
        _ => Err(help.into()),
    }
}

#[test]
fn score_by_seat_and_reject_invalid_records() {
    assert!(manifests(&PILOT).is_ok());
    assert!(manifests(&DEEP).is_ok());
    assert!(manifests(&BOUNDED).is_ok());
    for (seat, win, loss) in [(SideId::P1,Outcome::P1,Outcome::P2), (SideId::P2,Outcome::P2,Outcome::P1)] {
        assert_eq!(points(win,seat), Ok(1.));
        assert_eq!(points(loss,seat), Ok(0.));
        assert_eq!(points(Outcome::Draw,seat), Ok(0.5));
        assert!(points(Outcome::Aborted,seat).is_err());
    }
}
