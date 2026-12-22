//! Pack and independently replay predeclared projection windows.
use std::{collections::{HashMap, HashSet}, path::Path};
use pikapro::{SideId, Team};
use porygon::{Manifest, Outcome, Runner, Shard, Teams, agents::Random, archive,
    contract::{Stream, match_id, stream_seed}, shard::hex, teams::OPPONENT_MASK};

struct Trial {
    benchmark: Benchmark,
    first: [u64; 2],
    block: u64,
    policy: &'static str,
    id: &'static str,
    factor: f64,
}

impl Trial {
    fn header(&self) -> String {
        format!("experimental-pairs-1\t{}\t{}\t{}", self.id, self.policy, self.benchmark.rival())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Benchmark {
    V4Score,
    Cpu(&'static str),
}

impl Benchmark {
    fn rival(self) -> &'static str {
        match self {
            Self::V4Score => RIVAL,
            Self::Cpu(rival) => rival,
        }
    }
}

const PILOT: Trial = Trial {
    benchmark: Benchmark::V4Score,
    first: [232652800, 235929600],
    block: 24,
    policy: "projection-7810562e51b015d412a86d64c7ec3255d01f8aea23990da0660897609f5af763",
    id: "05dc5ffba9957b4ccd138e9b369110cb670bc95d1e2c100cdc4b0eac88aedec7",
    factor: 40.,
};

const DEEP: Trial = Trial {
    benchmark: Benchmark::V4Score,
    first: [239206400, 242483200],
    block: 40,
    policy: "projection-7810562e51b015d4dc6deaa0a563c519d01f8aea23990da0660897609f5af763",
    id: "1467933aa205b55f0311261530d31b1c9077f9bd2ef5b180d5ca378e0beb4835",
    factor: 80.,
};

const BOUNDED: Trial = Trial {
    benchmark: Benchmark::V4Score,
    first: [245760000, 249036800],
    block: 64,
    policy: "projection-497e5f3a976cfce180dfb9753151a9150e0e282f146d8ec38f0a6e36c6e7961f",
    id: "bf1dea716a01cec8a3ba8882c8bbcc3ef24f55f03e4a9fbe6edd4f77533ed31f",
    factor: 120.,
};

const RIVAL: &str = "fp-v4-0348cd39809c8d54339d2d1cfc2de09b4184ae1c38addb18a4605ce6c9afe3ab-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256-250000000ns-b0e09ba4d764ba26e74269e242a81ff75a8d9de1e7ff97a7462189d162cb3e33";

const V5_RIVAL: &str = "fp-v5-324abcefab4b3e6cb50a1d032889d4803cdb0ad5da0c4a516e95136fbbda03b7-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256-250000000ns-68089fdeaf752f9ec249f89fb895781f974e5201abb4d663bb6ba609c6a53fb3";

const V5: Trial = Trial {
    benchmark: Benchmark::Cpu(V5_RIVAL),
    first: [294912000, 298188800],
    block: 16,
    policy: "projection-Visits-0d6a0b28b9d90b9132bcf0ebf1b79823d0e7d778dee36aa81cbbffd68e33c8ff",
    id: "a3f17369ebda403321fcf9770b79a753c63970814dcc6ae42c0bbebc8afbe443",
    factor: 40.,
};

const V7: Trial = Trial {
    benchmark: Benchmark::Cpu("fp-v7-cfecd492b9315d05f4d091554c6fa0d3494d119f4d604409ba806e173a0d9549-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256-250000000ns-397ad1a6e0713733384293913f1ca5ab661089256f481bf0f08d6ea0a7380fb2"),
    first: [340787200, 344064000],
    block: 16,
    policy: "projection-BudgetedVisits(4100)-c20ef5b52f2e489be54a7b4876f499ad4e19642effbfda3e2c64b410a5286058",
    id: "839c87cfb0369b40151dac60143f9f4d3fd1dd03080c42b14f8bdf88de3d120d",
    factor: 160.,
};

const V7_RECALIBRATED: Trial = Trial {
    first: [347340800, 350617600],
    policy: "projection-BudgetedVisits(3550)-c20ef5b52f2e489be54a7b4876f499ad4e19642effbfda3e2c64b410a5286058",
    id: "e5fdaf574f1ca8f5151dac60143f9f4d9f146e006235d9203a5f3ebac58c09a1",
    ..V7
};

const V7_INTERPOLATED: Trial = Trial {
    first: [353894400, 357171200],
    policy: "projection-BudgetedVisits(3750)-c20ef5b52f2e489be54a7b4876f499ad4e19642effbfda3e2c64b410a5286058",
    id: "e5fdaf574f1ca8f5151dac60143f9f4d9f146e006235d9203f9181ef729dd2e7",
    ..V7
};

const V7_BATCHED: Trial = Trial {
    first: [360448000, 363724800],
    policy: "projection-Visits22k-74b669b1f86da88cd3faf90ce6bac83cea81ab8f483713a158639dc2feb78d70",
    id: "e6e5b4b282a7d0e2c092b23a2cfed1ff28f149c4a5e449618a30bb431dbc57af",
    ..V7
};

const V8: Trial = Trial {
    benchmark: Benchmark::Cpu("fp-v8-190ec768d0f9ba3b3093bff24041427ca563f0238e1a8c9fea95e24952aec061-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256-250000000ns-0d60cfcc743901b7402f391b07da34605143fbb38d8df27323a500281c385b81"),
    first: [396492800, 399769600],
    block: 16,
    policy: "projection-Visits21k-034c8cc098481b6a4fd7be11e7a5145173cc9b6a012de5c1416a852c656dd22c",
    id: "8872e844bf950f4664e5bb2ad8535b63a1190397af239eda3d829d5176f6c131",
    factor: 160.,
};

const V9: Trial = Trial {
    benchmark: Benchmark::Cpu("fp-v9-6ed2ae50217ee9e4a20bc42ba8803cb170776badc0de8ee6eac53da96b85440a-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256-250000000ns-2b31f31bc9a58a887973ce17001dd584f2f289878a5d67bbdb3b215510893f05"),
    first: [416153600, 419430400],
    block: 16,
    policy: "projection-PacedVisits(11)-863f92ed0fdd3ab39c177ab37db012114e06aef1311c90b55480aa42c5f1080d",
    id: "d0ba656464c1fdef1f99c7447db92945d584f38d0c4b51a076af513da9bcdd1c",
    factor: 160.,
};

const V10: Trial = Trial {
    benchmark: Benchmark::Cpu("fp-v10-601ba35d49eeb683be1837b81e98d9e068a1a39825c10ca135e88b1e1b53c339-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256-250000000ns-e4a6f9473bd78bebee7464880fc11f556cab57d1d81843c748c3860876ff5dee"),
    first: [491520000, 494796800],
    block: 32,
    policy: "projection-PacedVisits(10)-8566b0a4c020986d988c1e3ccd27b0f18667aaff5cdb5497b1ce3a912ccdfd83",
    id: "4cc235bacb3a588ccc7a9ef9aeec4a2d0c15198872767e83e7b8de88cf331a0e",
    factor: 160.,
};

fn manifests(trial: &Trial) -> Result<[Manifest;2], String> {
    let make = |label| Manifest::gen9ou("pikapro-teams:sets", label);
    let label = format!("{}/{}", trial.policy, trial.benchmark.rival());
    if hex(&make(label.clone()).hash()) != trial.id { return Err("frozen manifest drift".into()); }
    Ok(SideId::BOTH.map(|side| make(format!("{label}/{side:?}"))))
}

fn pack(trial: &Trial, root: &Path, out: &Path, seats: &[Manifest;2]) -> Result<(), String> {
    std::fs::create_dir(out).map_err(|e| e.to_string())?;
    let mut receipt = String::new();
    for (window, start) in ["a", "b"].into_iter().zip(trial.first) {
        let mut tapes = Vec::new();
        for i in 0..8 {
            let dir = root.join(format!("{window}{i}"));
            let text = std::fs::read_to_string(dir.join("pairs.tsv")).map_err(|e| format!("{dir:?}: {e}"))?;
            let mut lines = text.lines();
            let header = trial.header();
            if lines.next() != Some(header.as_str()) || lines.next() != Some("seed\tA_as_p1\tA_as_p2") {
                return Err(format!("unexpected receipt {dir:?}"));
            }
            if receipt.is_empty() {
                receipt.push_str(&format!("{header}\nseed\tA_as_p1\tA_as_p2\n"));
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
                receipt.push_str(&row);
                receipt.push('\n');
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
    std::fs::write(out.join("pairs.tsv"), receipt).map_err(|e| e.to_string())?;
    if matches!(trial.benchmark, Benchmark::Cpu(_)) {
        std::fs::copy(root.join("cpu.tsv"), out.join("cpu.tsv")).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[path = "arena/cost.rs"]
mod cost;
use cost::Cost;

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
    for previous in [&PILOT, &DEEP, &BOUNDED] {
        if previous.first == trial.first { break; }
        for start in previous.first {
            for seed in start..start+8*previous.block {
                for key in [seed, seed ^ OPPONENT_MASK] { seen.insert(roster(&draw(&sets, key)?)); }
            }
        }
    }
    let runner = Runner::new([&Random, &Random]);
    if matches!(trial.benchmark, Benchmark::Cpu(_)) {
        for (first,n) in [(252313600,48), (255590400,96), (258867200,4),
                          (262144000,144), (265420800,96), (268697600,96)] {
            for seed in first..first+n {
                for key in [seed, seed ^ OPPONENT_MASK] { seen.insert(roster(&draw(&sets,key)?)); }
            }
        }
    }
    let recent = matches!(trial.benchmark, Benchmark::Cpu(_)) && trial.benchmark != V5.benchmark;
    if recent {
        for (first,n) in [(V5.first[0],128), (V5.first[1],128), (301465600,4),
                          (321126400,4), (324403200,96), (327680000,96), (330956800,512),
                          (334233600,32), (337510400,32)] {
            for seed in first..first+n {
                for key in [seed, seed ^ OPPONENT_MASK] { seen.insert(roster(&draw(&sets,key)?)); }
            }
        }
    }
    for previous in [&V7, &V7_RECALIBRATED, &V7_INTERPOLATED, &V7_BATCHED] {
        if !recent || trial.first == previous.first { break; }
        for first in previous.first {
            for seed in first..first+8*previous.block {
                for key in [seed, seed ^ OPPONENT_MASK] { seen.insert(roster(&draw(&sets,key)?)); }
            }
        }
    }
    if [V8.benchmark, V9.benchmark, V10.benchmark].contains(&trial.benchmark) {
        for (first,n) in [(367001600,32), (370278400,32), (373555200,16), (376832000,128),
                          (380108800,128), (383385600,128), (386662400,4), (389939200,4), (393216000,32)] {
            for seed in first..first+n {
                for key in [seed, seed ^ OPPONENT_MASK] { seen.insert(roster(&draw(&sets,key)?)); }
            }
        }
    }
    if [V9.benchmark, V10.benchmark].contains(&trial.benchmark) {
        for (first,n) in [(V8.first[0],128), (V8.first[1],128), (403046400,16), (406323200,8),
                          (409600000,4), (412876800,32)] {
            for seed in first..first+n {
                for key in [seed, seed ^ OPPONENT_MASK] { seen.insert(roster(&draw(&sets,key)?)); }
            }
        }
    }
    if trial.benchmark == V10.benchmark {
        for (first,n) in [(V9.first[0],128), (V9.first[1],128), (422707200,16), (425984000,16),
                          (429260800,4096), (432537600,4096), (435814400,256), (439091200,256),
                          (442368000,4), (445644800,2048), (448921600,512), (458752000,32),
                          (462028800,32), (465305600,512), (468582400,512), (471859200,1024),
                          (475136000,1024), (484966400,4), (488243200,64)] {
            for seed in first..first+n {
                for key in [seed, seed ^ OPPONENT_MASK] { seen.insert(roster(&draw(&sets,key)?)); }
            }
        }
    }
    let mut total = 0.;
    let mut pass = true;
    let mut keys = HashSet::new();
    let mut expected = format!("{}\nseed\tA_as_p1\tA_as_p2\n", trial.header());
    let ledger = if matches!(trial.benchmark, Benchmark::Cpu(_)) {
        Some(std::fs::read_to_string(dir.join("cpu.tsv")).map_err(|e| e.to_string())?)
    } else { None };
    let mut rows = ledger.as_deref().map(str::lines);
    if let Some(lines) = &mut rows && lines.next() != Some("seed\tseat\twinner\tnative_ns\trival_us") {
        return Err("invalid CPU header".into());
    }
    for first in trial.first {
        let mut cost = Cost::default();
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
            expected.push_str(&seed.to_string());
            for side in SideId::BOTH {
                let m = &seats[side.index()];
                let key = match_id(m,seed,false);
                let g = games.remove(&key).ok_or_else(|| format!("missing {seed} {side:?}"))?;
                let played = runner.run([teams[0].clone(), teams[1].clone()], seed, Some(&g.decisions))?;
                if g != Shard::new(m, seed, false, played.outcome, played.turns, played.decisions) {
                    return Err(format!("replay mismatch {seed} {side:?}"));
                }
                let score = points(g.outcome, side)?;
                expected.push('\t');
                expected.push_str(g.outcome.as_str());
                if let Some(lines) = &mut rows {
                    cost.record(lines.next().ok_or("missing CPU row")?, seed, side, g.outcome)?;
                }
                sum += score;
                scores[side.index()] += score;
            }
            hist[(sum*2.) as usize] += 1;
            expected.push('\n');
        }
        let points = scores[0] + scores[1];
        let score = points/(2*pairs) as f64;
        match trial.benchmark {
            Benchmark::V4Score => pass &= score >= 0.35,
            Benchmark::Cpu(_) => {
                println!("native_ns={} rival_us={} matched={}", cost.native_ns, cost.rival_us, cost.matched());
                pass &= cost.matched();
            }
        }
        total += points;
        println!("first={first} seats={scores:?} pair_histogram={hist:?} score={score:.6}");
    }
    if !games.is_empty() { return Err("unexpected games".into()); }
    let path = dir.join("pairs.tsv");
    let legacy = [PILOT.first, DEEP.first].contains(&trial.first);
    if (!legacy || path.try_exists().map_err(|e| e.to_string())?)
        && std::fs::read_to_string(&path).map_err(|e| format!("{path:?}: {e}"))? != expected {
        return Err("paired receipt differs from replay".into());
    }
    if rows.is_some_and(|mut lines| lines.next().is_some()) { return Err("extra CPU rows".into()); }
    let n = (pairs*2) as f64;
    let radius = (trial.factor.ln()/(2.*n)).sqrt();
    let mean = total/(2.*n);
    println!("pairs={n} points={total} score={mean:.6} paired_interval=[{:.6},{:.6}]", mean-radius, mean+radius);
    match trial.benchmark {
        Benchmark::V4Score if !pass || mean-radius <= 0.35 => return Err("v4 score gate not met".into()),
        Benchmark::Cpu(_) if !pass => return Err("CPU budgets unmatched".into()),
        _ => {}
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let help = "v4 TRIAL pack RAW NEW_DIR | v4 TRIAL verify DIR
TRIAL is 3k, 7k, bounded, v5, v7-4100, v7-3550, v7-3750, v7-22k, v8-21k, v9-paced or v10-paced.
Replay both windows. V4 checks the 35% gate. Later versions check CPU matching only.
Example: v4 v8-21k verify probes/search/evidence/v8-21k. See docs/arena.md.";
    if args.iter().any(|a| a == "--help" || a == "-h") { println!("{help}"); return Ok(()); }
    let trial = match args.first().and_then(|x| x.to_str()) {
        Some("3k") => &PILOT,
        Some("7k") => &DEEP,
        Some("bounded") => &BOUNDED,
        Some("v5") => &V5,
        Some("v7-4100") => &V7,
        Some("v7-3550") => &V7_RECALIBRATED,
        Some("v7-3750") => &V7_INTERPOLATED,
        Some("v7-22k") => &V7_BATCHED,
        Some("v8-21k") => &V8,
        Some("v9-paced") => &V9,
        Some("v10-paced") => &V10,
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
fn cpu_receipt_matches_exact_seat_and_window_limits() {
    for ns in [949,950,1000,1050,1051] {
        let mut cost = Cost::default();
        let line = format!("7\tP1\tp2\t{ns}\t1");
        assert!(cost.record(&line, 7, SideId::P2, Outcome::P2).is_err());
        assert!(cost.record(&line, 7, SideId::P1, Outcome::P1).is_err());
        assert!(cost.record(&line, 8, SideId::P1, Outcome::P2).is_err());
        cost.record(&line, 7, SideId::P1, Outcome::P2).unwrap();
        assert_eq!(cost.matched(), (950..=1050).contains(&ns));
    }
    assert!(Cost::default().record("7\tP1\tp2\t1000\t0", 7, SideId::P1, Outcome::P2).is_err());
}

#[test]
fn score_by_seat_and_reject_invalid_records() {
    assert!(manifests(&PILOT).is_ok());
    assert!(manifests(&DEEP).is_ok());
    assert!(manifests(&BOUNDED).is_ok());
    assert!(manifests(&V5).is_ok());
    assert!(manifests(&V7).is_ok());
    assert!(manifests(&V7_RECALIBRATED).is_ok());
    assert!(manifests(&V7_INTERPOLATED).is_ok());
    assert!(manifests(&V7_BATCHED).is_ok());
    assert!(manifests(&V8).is_ok());
    assert!(manifests(&V9).is_ok());
    assert!(manifests(&V10).is_ok());
    assert_eq!(BOUNDED.factor, 3. * 40.);
    for trial in [&V7, &V7_RECALIBRATED, &V7_INTERPOLATED, &V7_BATCHED, &V8, &V9, &V10] {
        assert_eq!(trial.factor, 4. * 40.);
    }
    for (seat, win, loss) in [(SideId::P1,Outcome::P1,Outcome::P2), (SideId::P2,Outcome::P2,Outcome::P1)] {
        assert_eq!(points(win,seat), Ok(1.));
        assert_eq!(points(loss,seat), Ok(0.));
        assert_eq!(points(Outcome::Draw,seat), Ok(0.5));
        assert!(points(Outcome::Aborted,seat).is_err());
    }
}
