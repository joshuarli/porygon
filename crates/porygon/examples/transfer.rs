//! Fixed validation protocol in docs/transfer.md.
#[path = "arena/cost.rs"]
mod cost;
#[path = "arena/deadline.rs"]
mod deadline;
#[path = "arena/timed.rs"]
mod timed;
use cost::Cost;
use std::{collections::HashSet, path::Path};
use pikapro::{Format, SideId, Team, data::Stat};
use porygon::{Manifest, Outcome, Shard, Teams, contract::{match_id, stream_seed, Stream},
    shard::hex, teams::OPPONENT_MASK};

const EARLY: &str = "linear-60c6975aae258ec35c30b6f047d97a7e2d3ffbe19b3202bf32c1d7108ebfbd07";
#[path = "arena/frozen.rs"]
mod frozen;
use frozen::{FINAL,compose,epoch64};
const SIMPLE: &str = "pikapro-simple-setup-tera";
const FP: &str = "fp-8f541f80-revive-first-5ms-9958e7bfce4fd3b4c567a09ff5947e4d1a7e006783c24c92b3754990c2ca970b";
const ARENA: &str = "60301648637e7d5fe028ece9dec710808850b2f39e7569221d8746ab5787b339";

fn read_block(dir: &Path, first: u64, size: usize, policy: &str, rival: &str)
    -> Result<Vec<f64>, String> {
    read_frozen(dir, first, size, policy, rival, ARENA)
}

fn read_frozen(dir: &Path, first: u64, size: usize, policy: &str, rival: &str, arena: &str)
    -> Result<Vec<f64>, String> {
    read_measured(dir, first, size, policy, rival, arena, None)
}

fn read_measured(dir: &Path, first: u64, size: usize, policy: &str, rival: &str, arena: &str,
                 cost: Option<&mut Cost>) -> Result<Vec<f64>, String> {
    read_archived(dir, first, size, policy, &format!("{rival}-250000000ns-{arena}"), cost)
}

fn read_archived(dir: &Path, first: u64, size: usize, policy: &str, expected: &str,
                 mut cost: Option<&mut Cost>) -> Result<Vec<f64>, String> {
    let receipt = if cost.is_some() {
        Some(std::fs::read_to_string(dir.join("cpu.tsv")).map_err(|e| format!("{dir:?}/cpu.tsv: {e}"))?)
    } else { None };
    let mut costs = receipt.as_deref().map(str::lines);
    if let Some(rows) = &mut costs
        && rows.next() != Some("seed\tseat\twinner\tnative_ns\trival_us") {
        return Err("wrong clock columns".into());
    }
    let scores=visit_archived(dir,first,size,policy,expected,|tape,side| {
        if let (Some(total),Some(rows))=(&mut cost,&mut costs) {
            total.record(rows.next().ok_or("missing clock row")?,tape.match_seed,side,tape.outcome)?;
        }
        Ok(())
    })?;
    if costs.is_some_and(|mut rows|rows.next().is_some()) { return Err("extra clock row".into()); }
    Ok(scores)
}

fn visit_archived(dir: &Path, first: u64, size: usize, policy: &str, expected: &str,
                  observe: impl FnMut(&Shard, SideId) -> Result<(),String>) -> Result<Vec<f64>,String> {
    let text = std::fs::read_to_string(dir.join("pairs.tsv")).map_err(|e| format!("{dir:?}: {e}"))?;
    visit_receipt(dir,&text,first,size,policy,expected,observe)
}

fn visit_receipt(dir: &Path, text: &str, first: u64, size: usize, policy: &str, expected: &str,
                 mut observe: impl FnMut(&Shard, SideId) -> Result<(),String>) -> Result<Vec<f64>,String> {
    let mut lines = text.lines();
    let fields: Vec<_> = lines.next().ok_or("no header")?.split('\t').collect();
    let ["experimental-pairs-1", id, name, opponent] = fields.as_slice() else {
        return Err("bad header".into());
    };
    if *name != policy
        || lines.next() != Some("seed\tA_as_p1\tA_as_p2") {
        return Err("wrong policy, source or columns".into());
    }
    if *opponent != expected {
        return Err("unexpected opponent, budget or adapter".into());
    }
    let roles = porygon::shard::recorded_seats(&format!("{policy}/{opponent}"),id)?;
    let mut scores = Vec::new();
    for seed in first..first.checked_add(size as u64).ok_or("seed range overflow")? {
        let mut line = lines.next().ok_or("missing pair")?.split('\t');
        if line.next() != Some(&seed.to_string()) { return Err("wrong seed".into()); }
        let mut points = 0.;
        for (i, seat) in [Outcome::P1, Outcome::P2].into_iter().enumerate() {
            let key = match_id(&roles[i], seed, false);
            let tape = Shard::read(&dir.join(format!("{key}.shard")))?;
            let winner = tape.outcome.as_str();
            if tape.match_id != key || tape.match_seed != seed || tape.swapped
                || tape.manifest_hash != roles[i].hash() || line.next() != Some(winner) {
                return Err(format!("result mismatch {seed} {seat:?}"));
            }
            observe(&tape,SideId::BOTH[i])?;
            points += match tape.outcome {
                Outcome::Draw => 0.25,
                Outcome::P1 | Outcome::P2 => if tape.outcome == seat { 0.5 } else { 0. },
                Outcome::Aborted => return Err("incomplete game".into()),
            };
        }
        if line.next().is_some() { return Err("extra seat".into()); }
        scores.push(points);
    }
    if lines.next().is_some() { return Err("extra pair".into()); }
    Ok(scores)
}

fn roster(t: &Team) -> Vec<pikapro::data::SpeciesId> {
    let mut ids = t.sets.iter().map(|s| s.species).collect::<Vec<_>>();
    ids.sort();
    ids
}

fn pair(source: &Teams, seed: u64) -> Result<[Team; 2], String> {
    Ok([source.generate(stream_seed(seed, Stream::Teams))?,
        source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?])
}

fn audit(replication: bool) -> Result<Vec<bool>, String> {
    let source = Teams::gen9ou_sets()?;
    let mut seen = HashSet::new();
    for seed in 72000..76096 { seen.insert(roster(&source.generate(seed)?)); }
    let mut fast = Vec::new();
    let mut training = 0;
    let mut ranges = vec![(32768000, 4235), (36044800, 4096), (39321600, 1024)];
    if replication {
        ranges.extend([(42598400,4268), (42631168,4264), (42663936,4266),
                       (45875200,128), (49152000,64), (52428800,2048),
                       (55705600,32), (58982400,128), (62259200,256)]);
    }
    for (start, count) in ranges {
        let mut eligible = 0;
        for seed in start..start+count {
            let mut held_out = false;
            for s in [seed, seed ^ OPPONENT_MASK] {
                let team = source.generate(stream_seed(s, Stream::Teams))?;
                if !seen.insert(roster(&team)) { return Err(format!("repeated roster at {seed}")); }
                held_out |= fast_team(&team);
            }
            if start == 36044800 { fast.push(held_out); }
            if start == 32768000 && !held_out { training += 1; }
            if !held_out { eligible += 1; }
        }
        if matches!(start, 42598400 | 42631168 | 42663936) && eligible != 3072 {
            return Err("replica split drift".into());
        }
    }
    if training != 3072 { return Err("training split drift".into()); }
    println!("{} distinct rosters including prior and rejected training draws", seen.len());
    Ok(fast)
}

fn fast_team(team: &Team) -> bool {
    let dex = Format::gen9_ou().dex;
    team.sets.iter().filter(|m| dex.species(m.species).base_stats[Stat::Spe] >= 100).count() >= 3
}

#[cfg(test)]
fn lower(hist: &[usize; 9]) -> f64 {
    lower_at(hist, 80.)
}

#[path = "arena/interval.rs"]
mod interval;
use interval::lower_at;

fn test(label: &str, scores: &[f64], base: &[f64], include: impl Fn(usize) -> bool, minimum: f64)
    -> bool {
    report(label, scores, base, include, minimum, 80.)
}

fn report(label: &str, scores: &[f64], base: &[f64], include: impl Fn(usize) -> bool,
          minimum: f64, threshold: f64) -> bool {
    let mut hist = [0; 9];
    let (mut a, mut b) = (0., 0.);
    for (i, (&x, &y)) in scores.iter().zip(base).enumerate() {
        if include(i) {
            hist[((x-y+1.) * 4.) as usize] += 1;
            a += x;
            b += y;
        }
    }
    let n = hist.iter().sum::<usize>() as f64;
    let bound = lower_at(&hist, threshold);
    let delta = (a-b)/n;
    let radius = (2. * 40f64.ln() / n).sqrt();
    println!("{label} n={n} points={} vs {} delta={delta:.5} lower={bound:.5} Hoeffding=[{:.5},{:.5}] {hist:?}",
        a*2., b*2., delta-radius, delta+radius);
    bound > 0. && delta >= minimum
}

fn replicas(dir: &Path) -> Result<(), String> {
    const FP_BUILD: &str = "07a009594b57d1fc6432153391d27ea0d664c607000f133353b68f85c489baed";
    const BRIDGE: &str = "fp-v2-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256";
    let policies = [
        ("r1.final", "linear-bdd84073efd119858443705ca27f1bf1d334d9f3c15c80185f7e79e924e6d7f9"),
        ("r2.final", "linear-3972cc1e8208b103df28521300b9ca2e7af28c0976f63e405bea50b027096ff9"),
        ("r3.final", "linear-dd83a2a38eed4ff55bfd2ea78838e8e63debe3da389134fa67d0977b15429eea"),
    ];
    for simple in [true, false] {
        let read = |label: &str, id: &str| -> Result<Vec<f64>, String> {
            if simple {
                return read_frozen(&dir.join(format!("simple-{label}")), 52428800, 2048, id, SIMPLE, FP_BUILD);
            }
            let mut scores = Vec::new();
            for i in 0..8 {
                scores.extend(read_frozen(&dir.join(format!("rf{i}-{label}")), 62259200+i*32,
                    32, id, BRIDGE, FP_BUILD)?);
            }
            Ok(scores)
        };
        let baseline = read("heuristic", "heuristic-v2")?;
        println!("{}", if simple { "simple" } else { "fp-v2" });
        for (name, id) in policies {
            report(name, &read(name, id)?, &baseline, |_| true, 0., 120.);
        }
    }
    Ok(())
}

#[path = "arena/lead.rs"]
mod lead;
#[path = "arena/openings.rs"]
mod openings;
#[path = "arena/replication.rs"]
mod replication;
#[path = "arena/qualification.rs"]
mod qualification;
#[path = "arena/pair.rs"]
mod alternatives;
#[path = "arena/switches.rs"]
mod switches;
#[path = "arena/simple.rs"]
mod simple;

#[derive(Clone, Copy, PartialEq)]
enum Trial { Student, Mixed, Screen, Initial, Tuned, Frozen, Hybrid, Leads, Order }

struct SpeedReserves<'a>(&'a dyn porygon::agent::Agent);

impl porygon::agent::Agent for SpeedReserves<'_> {
    fn name(&self) -> &str { "lead48-speed-reserves" }
    fn decide(&self, v: &pikapro_view::PlayerView<'_>, legal: &pikapro::LegalActions,
              rng: &mut pikapro::BattleRng) -> Option<pikapro::Choice> {
        let choice = self.0.decide(v, legal, rng)?;
        if let pikapro::Choice::Team(order) = choice {
            let pikapro::Choice::Team(mut original) = porygon::agents::Heuristic.decide(v, legal, rng)?
                else { return None; };
            let pos = original.iter().position(|x| *x == order[0])?;
            original[..=pos].rotate_right(1);
            return Some(pikapro::Choice::Team(original));
        }
        Some(choice)
    }
}

fn prior_rosters(sets: &Teams, uniform: &Teams, trial: Trial)
    -> Result<HashSet<Vec<pikapro::data::SpeciesId>>, String> {
    let order = trial == Trial::Order;
    let leads = trial == Trial::Leads || order;
    let mixed = trial == Trial::Mixed;
    let hybrid = trial == Trial::Hybrid;
    let frozen = trial == Trial::Frozen || hybrid || leads;
    let mut seen = HashSet::new();
    for seed in 72000..76096 { seen.insert(roster(&sets.generate(seed)?)); }
    for (start, count) in [(32768000,4235), (68812800,128), (98304000,128),
                           (134348800,2100), (134381568,2087), (134414336,2116)] {
        for seed in start..start+count {
            for team in pair(sets, seed)? { seen.insert(roster(&team)); }
        }
    }
    if mixed || frozen {
        for source in [sets, uniform] {
            for seed in 173670400..173672309 {
                for team in pair(source, seed)? { seen.insert(roster(&team)); }
            }
        }
        for (i, source) in [sets, sets, uniform, uniform].into_iter().enumerate() {
            let first = 170393600 + i as u64 * 32768;
            for seed in first..first+4096 {
                for team in pair(source, seed)? { seen.insert(roster(&team)); }
            }
        }
    }
    if frozen {
        for source in [sets, uniform] {
            for seed in (183500800..183501312).chain(190054400..190057249) {
                for team in pair(source, seed)? { seen.insert(roster(&team)); }
            }
        }
        for (start, size, domains) in [(176947200,4096,4), (186777600,768,4),
                                       (193331200,4096,3), (196608000,128,1)] {
            for i in 0..domains {
                let source = if domains == 4 && i >= 2 { uniform } else { sets };
                let first = start + i * 32768;
                for seed in first..first+size {
                    for team in pair(source, seed)? { seen.insert(roster(&team)); }
                }
            }
        }
    }
    if hybrid || leads {
        for i in 0..4 {
            let first = 199884800 + i * 32768;
            let source = if i < 2 { sets } else { uniform };
            for seed in first..first+16384 {
                for team in pair(source, seed)? { seen.insert(roster(&team)); }
            }
        }
    }
    if leads {
        for i in 0..2 {
            let first = 203161600 + i * 32768;
            for seed in first..first+16384 {
                for key in [seed, seed ^ OPPONENT_MASK] {
                    if let Some(team) = compose(sets, uniform, key)? { seen.insert(roster(&team)); }
                }
            }
        }
        for seed in 206438400..206454784 {
            let source = if seed % 2 == 0 { sets } else { uniform };
            for team in pair(source, seed)? { seen.insert(roster(&team)); }
        }
        for (start, size, domains) in [(209715200,1536,3),(212992000,128,1),(216268800,4096,3)] {
            for i in 0..domains {
                let first = start + i * 32768;
                for seed in first..first+size {
                    for team in pair(sets, seed)? { seen.insert(roster(&team)); }
                }
            }
        }
    }
    if order {
        for i in 0..6 {
            let first = 219545600 + i * 32768;
            for seed in first..first+16384 {
                if i < 4 {
                    let source = if i < 2 { sets } else { uniform };
                    for team in pair(source, seed)? { seen.insert(roster(&team)); }
                } else {
                    for key in [seed, seed ^ OPPONENT_MASK] {
                        if let Some(team) = compose(sets, uniform, key)? { seen.insert(roster(&team)); }
                    }
                }
            }
        }
    }
    Ok(seen)
}

fn student_transfer(path: &Path, trial: Trial) -> Result<(), String> {
    use porygon::{agent::Agent, student::Student, Runner, play_verified};
    use porygon::exchange::{Exchange, INITIAL};
    let order = trial == Trial::Order;
    let leads = trial == Trial::Leads || order;
    let mixed = trial == Trial::Mixed;
    let screen = matches!(trial, Trial::Screen | Trial::Initial | Trial::Tuned);
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let model: Box<dyn Agent> = match trial {
        Trial::Leads | Trial::Order => Box::new(lead::Lead::decode(&text)?),
        Trial::Tuned | Trial::Frozen | Trial::Hybrid => Box::new(Exchange::decode(&text)?),
        Trial::Initial => Box::new(Exchange::new(Student::decode(&text)?, INITIAL)),
        _ => Box::new(Student::decode(&text)?),
    };
    let candidate = model.as_ref();
    let control = epoch64()?;
    let hybrid = trial == Trial::Hybrid;
    let frozen = trial == Trial::Frozen || hybrid || leads;
    let expected = if leads {
        "lead-33d9cae12b879925af1d55e785eefb608b06ae2607544004be827636152bc2e9"
    } else if frozen {
        "exchange-9133cb18c54c97f9340c0769f16f0b2651fa7a458cf8a46e7d6a43273be2f9e7"
    } else if mixed {
        "student-5d81563f21ae6cdddb3f55640674da88a31f23fe8cbbd17ff8448266453b130e"
    } else {
        "student-89ceade3d16c4ffec545f10b6ecde5bce00f68f97c9ee43c0b89b6d03ec3df62"
    };
    if (!screen && candidate.name() != expected) || control.name() != FINAL {
        return Err("student qualification identity mismatch".into());
    }
    let sets = Teams::gen9ou_sets()?;
    let uniform = Teams::gen9ou_uniform()?;
    let mut seen = prior_rosters(&sets, &uniform, trial)?;
    let parent = Student::decode(include_str!("../tests/fixtures/student32.txt"))?;
    let initial = if leads {
        Exchange::decode(include_str!("../tests/fixtures/exchange48.txt"))?
    } else { Exchange::new(parent.clone(), INITIAL) };
    let mut arms = vec![candidate, &control as &dyn Agent];
    if hybrid || leads { arms.extend([&parent as &dyn Agent, &initial]); }
    let stable = SpeedReserves(candidate);
    if order { arms = vec![&stable, &initial, candidate]; }
    let duel = porygon::Search::default();
    let simple = simple::Simple;
    let passed = std::thread::scope(|scope| {
        let mut jobs = Vec::new();
        for (i, (label, source, opponent)) in [
            ("sets/simple", &sets, &simple as &dyn Agent), ("sets/duel", &sets, &duel),
            ("uniform/simple", &uniform, &simple), ("uniform/duel", &uniform, &duel),
            ("hybrid/simple", &sets, &simple), ("hybrid/duel", &sets, &duel),
        ].into_iter().enumerate() {
            if (hybrid && i >= 2) || (!leads && i >= 4) { break; }
            let label = if hybrid { ["hybrid/simple", "hybrid/duel"][i] } else { label };
            let (start, size) = match trial {
                Trial::Order => (222822400, 4096),
                Trial::Leads => (219545600, 12288),
                Trial::Hybrid => (203161600, 12288),
                Trial::Student => (170393600, 4096),
                Trial::Mixed => (176947200, 4096),
                Trial::Frozen => (199884800, 16384),
                _ => (186777600, 768),
            };
            let first = start + i as u64 * 32768;
            let mut games = Vec::new();
            for seed in first..first+16384 {
                let teams = if hybrid || i >= 4 {
                    let Some(a) = compose(&sets, &uniform, seed)? else { continue };
                    let Some(b) = compose(&sets, &uniform, seed ^ OPPONENT_MASK)? else { continue };
                    [a, b]
                } else { pair(source, seed)? };
                for team in &teams {
                    if !seen.insert(roster(team)) { return Err(format!("repeated roster at {seed}")); }
                }
                games.push((seed, teams));
                if games.len() == size { break; }
            }
            if games.len() != size { return Err("insufficient valid pairs".into()); }
            let arms = arms.as_slice();
            jobs.push(scope.spawn(move || {
                let mut results = vec![Vec::new(); arms.len()];
                for (seed, teams) in games {
                    for (scores, &agent) in results.iter_mut().zip(arms) {
                        let mut sum = 0.;
                        for seat in SideId::BOTH {
                            let mut agents = [agent, opponent];
                            if seat == SideId::P2 { agents.swap(0,1); }
                            let game = play_verified(&Runner::new(agents), teams.clone(), seed)
                                .map_err(|e| format!("{label} {seed} {seat:?} {e}"))?;
                            sum += game.winner.map_or(0.25, |s| if s == seat { 0.5 } else { 0. });
                        }
                        scores.push(sum);
                    }
                }
                Ok::<_, String>((label, results))
            }));
        }
        let mut passed = true;
        for job in jobs {
            let (label, results) = job.join().map_err(|_| "evaluation worker failed")??;
            let third = if leads { "exchange48" } else { "initial" };
            let labels = if order { &["exchange48", "lead48"][..] } else { &["epoch64", "student32", third][..] };
            for (scores, base) in results[1..].iter().zip(labels) {
                let endpoint = if hybrid || leads { format!("{label}/{base}") } else { label.to_string() };
                passed &= report(&endpoint, &results[0], scores, |_| true, 0., if order { 240. } else if leads { 360. } else if hybrid { 120. } else { 80. });
            }
        }
        Ok::<_, String>(passed)
    })?;
    if screen || order {
        println!("exploratory only {}", arms[0].name());
        return Ok(());
    }
    let gate = if leads { "all_eighteen_pass" } else if hybrid { "all_six_pass" } else { "all_four_pass" };
    println!("distinct_rosters={} {gate}={passed}", seen.len());
    if !passed { return Err("student transfer gate not met".into()); }
    Ok(())
}

const DRIVER: &str = "397ad1a6e0713733384293913f1ca5ab661089256f481bf0f08d6ea0a7380fb2";
const V7: &str = "fp-v7-cfecd492b9315d05f4d091554c6fa0d3494d119f4d604409ba806e173a0d9549-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256";

fn projection_controls(root: &Path) -> Result<(), String> {
    const BUILD: &str = "a6b3f1044cde6c1506bf804093b3a348810beb369f26a1fee2df1731503fcb5e";
    for (peer, rival, first) in [("v7", V7, 367001600), ("simple", SIMPLE, 370278400)] {
        let read = |arm: &str, name: &str| read_frozen(&root.join(format!("{peer}-{arm}")),
            first, 32, &format!("projection-{name}-{BUILD}"), rival, DRIVER);
        let base = read("visits-22k", "Visits22k")?;
        for (arm, name) in [("small-prior", "SmallPrior"), ("heuristic-fallback", "HeuristicFallback"),
                            ("exchange-only", "ExchangeOnly")] {
            let scores = read(arm, name)?;
            let n = scores.len() as f64;
            let points = scores.iter().sum::<f64>() * 2.;
            let control = base.iter().sum::<f64>() * 2.;
            let delta = (points-control)/(2.*n);
            let squares = scores.iter().zip(&base).map(|(x,y)| (x-y-delta).powi(2)).sum::<f64>();
            let se = (squares/(n*(n-1.))).sqrt();
            println!("{peer} {arm} points={points} visits={control} delta={delta:.5} se={se:.5}");
        }
    }
    Ok(())
}

fn posterior_screen(root: &Path) -> Result<(), String> {
    const BUILD: &str = "11d369aadb3d2e266205b5877c02c7d2d615f86f45a5bd7311ef54057663c815";
    const BASE: &str = "1114983d87050ae99aabb19d4b36d9edec4f308b20628ecbab3b52de2b650f5c";
    let mut matched = true;
    let mut improved = false;
    enum Peer { FoulPlay, Simple }
    for opponent in [Peer::FoulPlay, Peer::Simple] {
        let (peer, rival, windows) = match opponent {
            Peer::FoulPlay => ("v7", V7, &[("a",376832000), ("b",380108800)][..]),
            Peer::Simple => ("simple", SIMPLE, &[("c",383385600)][..]),
        };
        let mut results = [Vec::new(), Vec::new(), Vec::new()];
        for &(window, first) in windows {
            for (i,(arm,name,build)) in [("visits-22k","Visits22k",BASE),
                ("uniform-sets","Inference(Uniform)",BUILD),
                ("calibrated-sets","Inference(Calibrated)",BUILD)].into_iter().enumerate() {
                let mut cost = Cost::default();
                let mut scores = Vec::new();
                for block in 0..8 {
                    let dir = root.join(format!("{window}{block}-{arm}"));
                    scores.extend(read_measured(&dir, first+16*block, 16, &format!("projection-{name}-{build}"),
                        rival, DRIVER, Some(&mut cost))?);
                }
                print!("{window} {arm} points={}", 2.*scores.iter().sum::<f64>());
                if matches!(opponent, Peer::FoulPlay) {
                    print!(" native_ns={} rival_us={} matched={}", cost.native_ns, cost.rival_us, cost.matched());
                    if i != 1 { matched &= cost.matched(); }
                } else {
                    print!(" native_ns={} rival_elapsed_us={}", cost.native_ns, cost.rival_us);
                }
                println!();
                results[i].extend(scores);
            }
        }
        let [base, uniform, fitted] = &results;
        let contrast = |label: &str, a: &[f64], b: &[f64]| {
            let n = a.len() as f64;
            let delta = (a.iter().sum::<f64>()-b.iter().sum::<f64>())/n;
            let squares = a.iter().zip(b).map(|(x,y)| (x-y-delta).powi(2)).sum::<f64>();
            let se = (squares/(n*(n-1.))).sqrt();
            report(&format!("{peer} {label} se={se:.5}"), a, b, |_| true, 0., 120.)
        };
        let primary = contrast("fitted-visits", fitted, base);
        if matches!(opponent, Peer::FoulPlay) { improved = primary; }
        contrast("uniform-visits", uniform, base);
        contrast("fitted-uniform", fitted, uniform);
    }
    if !improved || !matched { return Err(format!("posterior screen failed: improved={improved} matched={matched}")); }
    Ok(())
}

fn matched_challengers(reuse: u128, seeds: u128) -> bool {
    seeds > 0 && (95*seeds..=105*seeds).contains(&(100*reuse))
}

const V9: &str = "fp-v9-6ed2ae50217ee9e4a20bc42ba8803cb170776badc0de8ee6eac53da96b85440a-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256";

#[derive(Clone,Copy,Eq,PartialEq)]
enum SearchSchedule { Allocation, Forecast, Leaf, Replies, Support, Joint }

struct SearchTrial {
    schedule: SearchSchedule,
    base: &'static str,
    driver: &'static str,
    arms: [(&'static str,&'static str);3],
    opponent: (&'static str,&'static str),
    starts: [[u64;2];2],
}

const ALLOCATION: SearchTrial = SearchTrial {
    schedule: SearchSchedule::Allocation,
    driver: "8a097e68b83cef056ad95975cfa4a8553e2977b759ecf0650fecd6ef473dc9d1",
    base: "projection-PacedVisits(10)-8566b0a4c020986d988c1e3ccd27b0f18667aaff5cdb5497b1ce3a912ccdfd83",
    arms: [("base", ""),
        ("confidence", "-confidence-940caac733d8299972fd361461e957cae6e9e3f76247bb0d8006d0137fa8388d"),
        ("distilled", "-distilled-4fc130a161f94ab85abf28fdbfad78b7840bb91f55a2b95e2617ae6fab5ec7db")],
    opponent: ("v9", V9),
    starts: [[465305600,468582400], [471859200,475136000]],
};

const FORECAST: SearchTrial = SearchTrial {
    schedule: SearchSchedule::Forecast,
    driver: "e4a6f9473bd78bebee7464880fc11f556cab57d1d81843c748c3860876ff5dee",
    base: "projection-PacedVisits(10)-e4eb4d03307fa4445a5b983d61c09222e32755b4ed365144702485ac3eedc479",
    arms: [("base", ""),
        ("static", "-static-visits-835c5a83de1d629c6dd74a116eb5884ba73e8726531a95d1af5c43588e125468"),
        ("learn", "-forecast-visits-835c5a83de1d629c6dd74a116eb5884ba73e8726531a95d1af5c43588e125468")],
    opponent: ("v10", "fp-v10-601ba35d49eeb683be1837b81e98d9e068a1a39825c10ca135e88b1e1b53c339-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256"),
    starts: [[501350400,504627200], [507904000,511180800]],
};

const LEAF: SearchTrial = SearchTrial {
    schedule: SearchSchedule::Leaf,
    driver: FORECAST.driver,
    base: "projection-PacedVisits(",
    arms: [("base", "10)-4855f5ece84463a7c09e0c4477740fe051cd33d4bc8e8b3f0bd85fc6611160c2"),
        ("scale", "10)-4855f5ece84463a7c09e0c4477740fe051cd33d4bc8e8b3f0bd85fc6611160c2-scaled-leaf-247585a6478a95b79e425391e4cf19e11afa655b39cd8f39fb1ebcdfb39c57c3"),
        ("blend", "6)-4855f5ece84463a7c09e0c4477740fe051cd33d4bc8e8b3f0bd85fc6611160c2-blended-odd-247585a6478a95b79e425391e4cf19e11afa655b39cd8f39fb1ebcdfb39c57c3")],
    opponent: FORECAST.opponent,
    starts: [[553779200,557056000], [560332800,563609600]],
};

const REPLIES: SearchTrial = SearchTrial {
    schedule: SearchSchedule::Replies,
    driver: FORECAST.driver,
    base: "projection-PacedVisits(10)-f445d96f2474cde43e3aca7233a69ead1670356c1b7feec4ed2a3e937457dc93",
    arms: [("base", ""),
        ("raw", "-raw-replies-5-8e9433b07967e284c129d50a4ba7613aeb49f07d75b42227f13e97ba7bd6ece0"),
        ("fit", "-fitted-replies-5-8e9433b07967e284c129d50a4ba7613aeb49f07d75b42227f13e97ba7bd6ece0")],
    opponent: FORECAST.opponent,
    starts: [[642252800,645529600], [648806400,652083200]],
};

const SUPPORT: SearchTrial = SearchTrial {
    schedule: SearchSchedule::Support,
    driver: FORECAST.driver,
    base: "projection-",
    arms: [("base","PacedVisits(10)-499b18bc6a33e1fde62b707bcfebe24d91ef05b4e9299dd1ef12ca5e5b7d6b80"),
        ("wide","Wide(10)-159a61abe93ea383bb5cfe1e25ff8623dcd37ffe3a691bc33b81353005b7625f"),
        ("cycle","Systematic(10)-159a61abe93ea383bb5cfe1e25ff8623dcd37ffe3a691bc33b81353005b7625f")],
    opponent: FORECAST.opponent,
    starts: [[675020800,678297600],[681574400,684851200]],
};

const JOINT: SearchTrial = SearchTrial {
    schedule: SearchSchedule::Joint,
    driver: "7734f8607763907384d16a5394b8494519abef6bfe1be6f149f193d61058fc41",
    base: "projection-",
    arms: [("base","PacedVisits(10)-570aeadb91976b75f689f7a01ab7b6716eea781cc997c4c45303d66b8a0e0c45"),
        ("joint","PacedVisits(9)-570aeadb91976b75f689f7a01ab7b6716eea781cc997c4c45303d66b8a0e0c45-joint-visits-8cbf0e2335679ed172f6577dcea15175a41fd92fc1969beb50d22c16d3ca45d1"),
        ("prior","PacedVisits(9)-570aeadb91976b75f689f7a01ab7b6716eea781cc997c4c45303d66b8a0e0c45-prior-visits-361976149ab465b0c6ee2def515393b810a338e38b5528f0caf4539d4f3825f7")],
    opponent: FORECAST.opponent,
    starts: [[711065600,714342400],[717619200,720896000]],
};

type SearchWindow = (&'static str, &'static str, [&'static str;2], [u64;2], usize);

impl SearchTrial {
    fn windows(&self) -> [SearchWindow;2] {
        let pairs = match self.schedule {
            SearchSchedule::Leaf | SearchSchedule::Replies | SearchSchedule::Support | SearchSchedule::Joint => 32,
            SearchSchedule::Allocation | SearchSchedule::Forecast => 16,
        };
        [(self.opponent.0, self.opponent.1, ["a","b"], self.starts[0], pairs),
            ("simple", SIMPLE, ["c","d"], self.starts[1], 32)]
    }
}

fn search_draws(schedule: SearchSchedule) -> Result<usize, String> {
    search_rosters(schedule).map(|s| s.len())
}

fn search_rosters(schedule: SearchSchedule) -> Result<HashSet<Vec<pikapro::data::SpeciesId>>,String> {
    let source = Teams::gen9ou_sets()?;
    let mut seen = HashSet::new();
    let wide = matches!(schedule,SearchSchedule::Support | SearchSchedule::Joint);
    let identity = |t:&Team| {
        if !wide { return roster(t); }
        let mut species = t.sets.iter().map(|s| pikapro_protocol::details_species(s.species)).collect::<Vec<_>>();
        species.sort();
        species
    };
    let prior = if wide { 65536 } else { 4096 };
    for seed in 72000..72000+prior {
        if !seen.insert(identity(&source.generate(seed)?)) { return Err(format!("repeated prior at {seed}")); }
    }
    let mut add = |first, len| {
        for seed in first..first+len {
            for team in pair(&source, seed)? {
                if !seen.insert(identity(&team)) { return Err(format!("repeated roster at {seed}")); }
            }
        }
        Ok(())
    };
    if wide {
        for start in [294912000,298188800,340787200,344064000,347340800,350617600,353894400,
                      357171200,360448000,363724800,396492800,399769600,416153600,419430400] {
            add(start,128)?;
        }
    }
    for trial in [&ALLOCATION,&FORECAST,&LEAF,&REPLIES,&SUPPORT,&JOINT] {
        let pilots: &[(u64,u64)] = match trial.schedule {
            SearchSchedule::Allocation => &[(442368000,4),(445644800,2048),(448921600,512),(458752000,32),(462028800,32)],
            SearchSchedule::Forecast => &[(484966400,4),(488243200,64),(491520000,256),(494796800,256),(498073600,96)],
            SearchSchedule::Leaf => &[(543948800,8),(547225600,96),(550502400,96),(576716800,128),(579993600,128),
                                    (583270400,128),(586547200,128)],
            SearchSchedule::Replies => &[(609484800,4),(612761600,256),(616038400,256)],
            SearchSchedule::Support => &[(655360000,4),(658636800,256),(661913600,256)],
            SearchSchedule::Joint => &[(694681600,4),(697958400,256),(701235200,256),(704512000,256),(707788800,256),(789708800,256),(792985600,256)],
        };
        for &(first,n) in pilots { add(first,n)?; }
        for (_,_,_,starts,size) in trial.windows() {
            for start in starts { add(start,32*size as u64)?; }
        }
        if trial.schedule==schedule { return Ok(seen); }
    }
    Err("missing search schedule".into())
}

fn search_screen(root: &Path, trial: &SearchTrial) -> Result<(), String> {
    let name = match trial.schedule {
        SearchSchedule::Allocation => "allocation",
        SearchSchedule::Forecast => "forecast",
        SearchSchedule::Leaf => "leaf",
        SearchSchedule::Replies => "replies",
        SearchSchedule::Support => "support",
        SearchSchedule::Joint => "joint",
    };
    let arms = trial.arms;
    println!("distinct rosters including prior, calibration and distillation={}", search_draws(trial.schedule)?);
    let mut matched = true;
    let mut improved = true;
    let threshold = match trial.schedule {
        SearchSchedule::Leaf => 160.,
        SearchSchedule::Joint => 120.,
        _ => 80.,
    };
    for (label, rival, windows, starts, size) in trial.windows() {
        let mut scores = [Vec::new(), Vec::new(), Vec::new()];
        for (window, first) in windows.into_iter().zip(starts) {
            let mut costs = [Cost::default(), Cost::default(), Cost::default()];
            for block in 0..32 {
                let seed = first + (block*size) as u64;
                for (i,(arm,suffix)) in arms.into_iter().enumerate() {
                    let dir = root.join(format!("{window}{block:02}-{arm}"));
                    scores[i].extend(read_measured(&dir, seed, size, &format!("{}{suffix}", trial.base),
                        rival, trial.driver, Some(&mut costs[i]))?);
                }
            }
            for ((arm,_), cost) in arms.into_iter().zip(&costs) {
                let relative = matched_challengers(cost.native_ns, costs[0].native_ns);
                let external = rival == SIMPLE || cost.matched();
                matched &= relative && external;
                let clock = if rival == SIMPLE { "wall" } else { "cpu" };
                println!("{label} {first} {arm} native_ns={} rival_{clock}_us={} matched={}",
                    cost.native_ns, cost.rival_us, relative && external);
            }
        }
        if trial.schedule == SearchSchedule::Joint {
            let endpoint = format!("{label}/joint-vs-base");
            let shared = report(&endpoint, &scores[1], &scores[0], |_| true, 0., threshold);
            println!("joint vs base on {label} passed={shared}");
        }
        for i in 0..2 {
            let endpoint = format!("{label}/{}", arms[i].0);
            improved &= report(&endpoint, &scores[2], &scores[i], |_| true, 0., threshold);
        }
    }
    if !matched || !improved { return Err(format!("{name} screen failed: matched={matched} improved={improved}")); }
    Ok(())
}

#[test]
fn allocation_uses_disjoint_prior_learning_calibration_and_test_draws() {
    assert_eq!(search_draws(SearchSchedule::Allocation).unwrap(), 4096 + 2 * (4+2048+512+64+3072));
}

#[test]
fn forecast_draws_also_exclude_allocation_and_v10() {
    assert_eq!(search_draws(SearchSchedule::Forecast).unwrap(), 15496 + 2 * (4+64+512+96+3072));
}

#[test]
fn leaf_screen_excludes_the_forecast_and_all_calibrations() {
    assert_eq!(search_draws(SearchSchedule::Leaf).unwrap(), 22992 + 2 * (8+192+256+256+4096));
    assert_eq!(LEAF.windows().map(|w| w.4),[32,32]);
}

#[test]
fn replies_exclude_all_prior_search_windows_and_calibrations() {
    assert_eq!(search_draws(SearchSchedule::Replies).unwrap(), 32608 + 2 * (4+512+4096));
    assert_eq!(REPLIES.windows().map(|w| w.4),[32,32]);
}

#[test]
fn wide_search_checks_disclosed_rosters_against_v7_training_and_both_paced_tests() {
    assert_eq!(search_draws(SearchSchedule::Support).unwrap(), 41832 + 61440 + 2 * (14*128+4+512+4096));
}

#[test]
fn joint_search_excludes_every_prior_window_and_calibration() {
    assert_eq!(search_draws(SearchSchedule::Joint).unwrap(),116080 + 2 * (4+1536+4096));
    assert_eq!(JOINT.windows().map(|w| w.4),[32,32]);
}

fn guided_screen(root: &Path) -> Result<(), String> {
    const BUILD: &str = "14fba62e3a04bc7055fe60abd669fbdd18cf36eea2f9077fb95f7566599f97c4";
    let source = Teams::gen9ou_sets()?;
    let mut seen = HashSet::new();
    for seed in 72000..76096 { seen.insert(roster(&source.generate(seed)?)); }
    for first in [422707200, 425984000] {
        for seed in first..first+16 {
            for t in pair(&source, seed)? { seen.insert(roster(&t)); }
        }
    }
    let mut matched = true;
    let mut improved = true;
    for (label, rival, starts, blocks, size) in [
        ("simple", SIMPLE, [("a",429260800), ("b",432537600)], 32, 128),
        ("v9", V9, [("c",435814400), ("d",439091200)], 16, 16),
    ] {
        let mut scores = [Vec::new(), Vec::new()];
        for (window,first) in starts {
            let mut costs = [Cost::default(), Cost::default()];
            for i in 0..blocks {
                let start = first + (i*size) as u64;
                for seed in start..start + size as u64 {
                    for t in pair(&source, seed)? {
                        if !seen.insert(roster(&t)) { return Err(format!("repeated roster {seed}")); }
                    }
                }
                for (j, policy) in ["guided-reuse", "guided-seeds"].iter().enumerate() {
                    let path = root.join(format!("{window}{i:02}-{policy}"));
                    scores[j].extend(read_measured(&path, start, size, policy, rival, BUILD, Some(&mut costs[j]))?);
                }
            }
            let [reuse, seeds] = costs.map(|c| c.native_ns);
            let pass = matched_challengers(reuse, seeds);
            println!("{label} {first} reuse_ns={reuse} seeds_ns={seeds} matched={pass}");
            matched &= pass;
        }
        let [reuse, seeds] = scores;
        improved &= report(label, &reuse, &seeds, |_| true, 0., 40.);
    }
    println!("distinct rosters including prior and calibration={}", seen.len());
    if !matched || !improved { return Err(format!("reuse screen failed: matched={matched} improved={improved}")); }
    Ok(())
}

#[test]
fn matched_spending_compares_the_two_native_totals() {
    for cost in [95, 100, 105] { assert!(matched_challengers(cost, 100)); }
    for cost in [0, 94, 106] { assert!(!matched_challengers(cost, 100)); }
    assert!(!matched_challengers(0, 0));
}

fn main() -> Result<(), String> {
    if std::env::args_os().skip(1).any(|s| s == "-h" || s == "--help") {
        println!("transfer DIRECTORY [replicas]
transfer student|mixed|frozen|hybrid|leads MODEL
transfer screen|exchange|tuned|order MODEL
transfer controls DIRECTORY
transfer posterior DIRECTORY
transfer guided DIRECTORY
transfer allocation DIRECTORY
transfer forecast DIRECTORY
transfer leaf DIRECTORY
transfer replies DIRECTORY
transfer support DIRECTORY
transfer joint DIRECTORY
transfer openings NEW_DIRECTORY
transfer switches NEW_DIRECTORY
transfer replication NEW_DIRECTORY
transfer qualification NEW_FILE
transfer reserve-replies|reserve-series|reserve-guard|reserve-v11|reserve-sampled|reserve-children|reserve-choices NEW_FILE
transfer reserve-completion|reserve-platinum|reserve-endurance|reserve-allocation|reserve-direct|reserve-clocks|reserve-tuning|reserve-successor NEW_FILE
transfer platinum|endurance DIRECTORY
transfer successor smoke|calibration|confirmation|trial ROOT
transfer deadlines DIRECTORY
transfer deadline-window ID FIRST PAIRS costs|35|50|55|60|70 DIRECTORY
transfer repeat-cal|repeat-confirm|repeat DIRECTORY
transfer guard-cal|guard-confirm|guard DIRECTORY
transfer v11-cal|v11-confirm|v11 DIRECTORY
transfer challenger-cal|challenger-confirm|challenger DIRECTORY

Run a frozen paired test or an exploratory screen. Frozen tests require
the matching checkpoint and exit nonzero on an unmet gate. Screen uses
a student, exchange uses its initial tactical head and tuned uses a
trained exchange checkpoint. Order isolates reserve sorting on Lead48. See docs/exchange.md for budgets.
Controls checks the eight extracted projection arms and prints paired differences.
Posterior checks all 72 held-out blocks, the v7 spending limits and the positive primary bound.
Guided checks four matched Reuse and Seeds windows and two paired score bounds.
Allocation compares the distilled response to confidence and paced Visits. See docs/paired-search.md.
Forecast compares the trained value with the recalibrated donor and unchanged Visits.
Example: transfer forecast trials
Leaf compares blended tree evaluation to paced and slope-only controls.
Example: transfer leaf trials
Replies tests the fitted distribution against raw visits and unrestricted search.
Example: transfer replies trials
Support tests systematic sampling against independent draws and the original Visits prior.
Example: transfer support trials
Joint tests a common root with and without the distilled prior against Paced Visits.
Example: transfer joint trials
Replication tests frozen Lead48 on two fresh panels (see docs/exchange.md).
Example: transfer replication panels
Qualification excludes earlier search and native draws before reserving both challenger panels.
Example: transfer qualification schedule.tsv
Reserve-replies checks the v10 replication windows against the entire challenger schedule.
Example: transfer reserve-replies windows.tsv
Reserve-series extends that audit to the direct matches and separate self-play splits.
Example: transfer reserve-series series.tsv
Repeat compares the frozen reply filter with two v10 controls on reserved blocks.
Example: transfer repeat trials
Guard repeats the three-arm test with the 60 ms stop signal and new reservations.
Example: transfer reserve-guard windows.tsv
Example: transfer guard trials
V11 checks fresh spending and both paired windows against the corrected Taunt adapter.
Example: transfer reserve-v11 windows.tsv
Example: transfer v11 trials
Reserve new paired games for sampled replies against the first fitted filter.
Example: transfer reserve-sampled windows.tsv
Reserve separate matches for the refitted and masked reply models against their parent.
Example: transfer reserve-children windows.tsv
Reserve the direct comparison of the player shortlist with its parent.
Example: transfer reserve-choices windows.tsv
Reserve two population panels against earlier draws and both prior banks.
Example: transfer reserve-completion schedule.tsv
Platinum checks both original 250 ms v11 panels against 55% at matched CPU.
Endurance checks two disjoint v11 panels with a 500 ms decision ceiling.
Reserve-allocation excludes both 55% schedules from search policy training and evaluation.
Example: transfer reserve-allocation allocation.tsv
Reserve-direct excludes the six-policy experiment and the adjudicated v11 smoke before
reserving both marginal-reply and adaptive-depth direct comparisons.
Example: transfer reserve-direct direct.tsv
Reserve-clocks excludes both direct comparisons before the v11 deadline rehearsal.
Example: transfer reserve-clocks clocks.tsv
Reserve-tuning checks matched policy perturbations and their direct comparison after the rehearsal.
Example: transfer reserve-tuning tuning.tsv
Reserve-successor excludes all the training and test rosters through the reply update.
Example: transfer reserve-successor successor.tsv
Successor replays registered v11 blocks under ROOT/STAGE/PLAYER/blocks for narrow and fitted.
Smoke checks replay. Calibration and confirmation require matched CPU and reliable clocks.
Trials require the challenger above 55%, parent above 50% and both paired gains positive.
Example: transfer successor trial comparison
Example: transfer reserve-endurance windows.tsv
Deadlines audits a complete adjudicated v11 block without qualifying a player.
Example: transfer deadlines trial
Deadline-window checks an exact sequence of 32-pair blocks in 0000, 0001 and so on.
Use the preregistered identity and count. Costs omits scores. Percent targets require
both paired lower bounds, CPU matching and each player's reliability.
Example: transfer deadline-window ID 1064960000 4 costs window
Example: transfer endurance trials
Example: transfer reserve-platinum windows.tsv
Example: transfer platinum trials
Challenger checks v10 CPU spending on calibration, confirmation or two fresh score windows.
Example: transfer challenger trials
Openings plays and verifies all 36 lead pairings on the schedule in docs/exchange.md.
It writes three models, the response matrices and paired bounds. Use an absent directory.
Example: transfer openings measured
Switches pairs the first voluntary Lead48 switch with its best move. See docs/exchange.md.
It writes a selector, paired outcomes and bounds, exiting nonzero on a failed screen.
Example: transfer switches result
Example: transfer guided retained
Example: transfer posterior priors
Example: transfer controls controls
Example: transfer leads crates/porygon/tests/fixtures/lead48.txt");
        return Ok(());
    }
    let args=std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.first().is_some_and(|s|s=="successor") {
        let [_,stage,root]=args.as_slice() else {
            return Err("expected successor STAGE ROOT".into());
        };
        return timed::successor(stage.to_str().ok_or("invalid stage")?,Path::new(root));
    }
    if args.first().is_some_and(|s|s=="deadline-window") {
        let [_,id,first,pairs,gate,root]=args.as_slice() else {
            return Err("expected deadline-window ID FIRST PAIRS costs|35|50|55|60|70 DIRECTORY".into());
        };
        let first=first.to_str().and_then(|v|v.parse().ok()).ok_or("invalid first seed")?;
        let pairs=pairs.to_str().and_then(|v|v.parse().ok()).ok_or("invalid pair count")?;
        return timed::window(id.to_str().ok_or("invalid id")?,first,pairs,gate.to_str().ok_or("invalid gate")?,Path::new(root));
    }
    if let [mode, model] = args.as_slice() {
        let trial = match mode.to_str() {
            Some("deadlines") => return timed::audit(Path::new(model)),
            Some("controls") => return projection_controls(Path::new(model)),
            Some("posterior") => return posterior_screen(Path::new(model)),
            Some("guided") => return guided_screen(Path::new(model)),
            Some("allocation") => return search_screen(Path::new(model), &ALLOCATION),
            Some("forecast") => return search_screen(Path::new(model), &FORECAST),
            Some("leaf") => return search_screen(Path::new(model), &LEAF),
            Some("replies") => return search_screen(Path::new(model), &REPLIES),
            Some("support") => return search_screen(Path::new(model), &SUPPORT),
            Some("joint") => return search_screen(Path::new(model), &JOINT),
            Some("openings") => return openings::run(Path::new(model)),
            Some("switches") => return switches::run(Path::new(model)),
            Some("replication") => return replication::run(Path::new(model)),
            Some("qualification") => return qualification::plan(Path::new(model)),
            Some("reserve-replies") => return qualification::reserve_replies(Path::new(model),qualification::Through::Replies),
            Some("reserve-series") => return qualification::reserve_replies(Path::new(model),qualification::Through::Series),
            Some("reserve-guard") => return qualification::reserve_replies(Path::new(model),qualification::Through::Guard),
            Some("reserve-v11") => return qualification::reserve_replies(Path::new(model),qualification::Through::V11),
            Some("reserve-sampled") => return qualification::reserve_replies(Path::new(model),qualification::Through::Sampled),
            Some("reserve-children") => return qualification::reserve_replies(Path::new(model),qualification::Through::Children),
            Some("reserve-choices") => return qualification::reserve_replies(Path::new(model),qualification::Through::Choices),
            Some("reserve-completion") => return qualification::reserve_completion(Path::new(model)),
            Some("reserve-platinum") => return qualification::reserve_platinum(Path::new(model)),
            Some("platinum") => return qualification::platinum(Path::new(model)),
            Some("reserve-endurance") => return qualification::reserve_endurance(Path::new(model)),
            Some("endurance") => return qualification::endurance(Path::new(model)),
            Some("reserve-allocation") => return qualification::reserve_allocation(Path::new(model)),
            Some("reserve-direct") => return qualification::reserve_direct(Path::new(model)),
            Some("reserve-clocks") => return qualification::reserve_clocks(Path::new(model)),
            Some("reserve-tuning") => return qualification::reserve_tuning(Path::new(model)),
            Some("reserve-successor") => return qualification::reserve_successor(Path::new(model)),
            Some("v11-cal") => return qualification::v11(Path::new(model),qualification::Phase::Calibration),
            Some("v11-confirm") => return qualification::v11(Path::new(model),qualification::Phase::Confirmation),
            Some("v11") => return qualification::v11(Path::new(model),qualification::Phase::Trial),
            Some("guard-cal") => return qualification::guard(Path::new(model),qualification::Phase::Calibration),
            Some("guard-confirm") => return qualification::guard(Path::new(model),qualification::Phase::Confirmation),
            Some("guard") => return qualification::guard(Path::new(model),qualification::Phase::Trial),
            Some("repeat-cal") => return qualification::repeat(Path::new(model),qualification::Phase::Calibration),
            Some("repeat-confirm") => return qualification::repeat(Path::new(model),qualification::Phase::Confirmation),
            Some("repeat") => return qualification::repeat(Path::new(model),qualification::Phase::Trial),
            Some("challenger-cal") => return qualification::external(Path::new(model),qualification::Phase::Calibration),
            Some("challenger-confirm") => return qualification::external(Path::new(model),qualification::Phase::Confirmation),
            Some("challenger") => return qualification::external(Path::new(model),qualification::Phase::Trial),
            Some("student") => Some(Trial::Student),
            Some("mixed") => Some(Trial::Mixed),
            Some("screen") => Some(Trial::Screen),
            Some("exchange") => Some(Trial::Initial),
            Some("order") => Some(Trial::Order),
            Some("leads") => Some(Trial::Leads),
            Some("hybrid") => Some(Trial::Hybrid),
            Some("frozen") => Some(Trial::Frozen),
            Some("tuned") => Some(Trial::Tuned),
            _ => None,
        };
        if let Some(trial) = trial { return student_transfer(Path::new(model), trial); }
    }
    let root = std::env::args_os().nth(1).ok_or("expected transfer directory")?;
    let dir = Path::new(&root);
    let replication = match std::env::args().nth(2).as_deref() {
        None => false,
        Some("replicas") => true,
        _ => return Err("expected transfer DIRECTORY [replicas]".into()),
    };
    let fast = audit(replication)?;
    if replication { return replicas(dir); }
    let simple = |name, id| read_block(&dir.join(name), 36044800, 4096, id, SIMPLE);
    let candidate = simple("simplefinal", FINAL)?;
    let baseline = simple("simpleheuristic", "heuristic-v2")?;
    let early = simple("simpleearly", EARLY)?;
    let mut passed = test("simple", &candidate, &baseline, |_| true, 0.03);
    passed &= test("early", &candidate, &early, |_| true, 0.);
    passed &= test("fast", &candidate, &baseline, |i| fast[i], 0.);
    let mut challenger = Vec::new();
    let mut control = Vec::new();
    for i in 0..8 {
        let first = 39321600 + i*128;
        challenger.extend(read_block(&dir.join(format!("fp{i}final")), first, 128, FINAL, FP)?);
        control.extend(read_block(&dir.join(format!("fp{i}heuristic")), first, 128, "heuristic-v2", FP)?);
    }
    passed &= test("fp", &challenger, &control, |_| true, 0.03);
    if !passed { return Err("transfer criterion not met".into()); }
    Ok(())
}

#[test]
fn bounds_respect_null_direction_and_sample_size() {
    let mut h = [0; 9];
    h[4] = 1024;
    assert!(lower(&h) < 0.);
    h[4] = 0;
    h[8] = 1;
    assert!(lower(&h) < 0.);
    h[8] = 1024;
    assert!(lower(&h) > 0.95);
    h[0] = 1024;
    assert!(lower(&h) < 0.);
}

#[test]
fn hybrid_draws_interleave_independent_sources() {
    let sets = Teams::gen9ou_sets().unwrap();
    let uniform = Teams::gen9ou_uniform().unwrap();
    let (seed, team) = (1..100).find_map(|seed| {
        compose(&sets, &uniform, seed).unwrap().map(|team| (seed, team))
    }).unwrap();
    let a = sets.generate(stream_seed(seed, Stream::Teams)).unwrap();
    let b = uniform.generate(stream_seed(seed ^ (1 << 48), Stream::Teams)).unwrap();
    assert_eq!(team.sets.len(), 6);
    for i in 0..3 {
        assert_eq!(team.sets[2*i], a.sets[i]);
        assert_eq!(team.sets[2*i+1], b.sets[i]);
    }
}

#[test]
fn preview_predictions_are_legal_and_ignore_private_sets() {
    use pikapro::{Battle, BattleOptions, BattleRng, Choice, Seed};
    use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};
    use porygon::agent::Agent;
    let text = include_str!("../tests/fixtures/lead48.txt");
    let policy = lead::Lead::decode(text).unwrap();
    assert!(lead::Lead::decode(&text.replacen("0.003", "0.103", 1)).is_err());
    let source = Teams::gen9ou_sets().unwrap();
    for side in SideId::BOTH {
        let decide = |change| {
            let mut teams = [source.generate(15).unwrap(), source.generate(26).unwrap()];
            if change {
                for mon in &mut teams[side.foe().index()].sets {
                    mon.moves.swap(0,1);
                    mon.item = None;
                }
            }
            let mut battle = Battle::new(Format::gen9_ou(), teams, BattleOptions::new(Seed::fast(71))).unwrap();
            let mut tracker = PublicTracker::for_format(battle.format());
            for e in battle.drain_events() { tracker.apply(&e); }
            let own = OwnOverlay::from_request(&battle.request_data(side));
            let shown = pikapro::legal::shown_actions(&battle, side, &own.revealed());
            let view = PlayerView::new(side, &tracker, &own);
            let choices = (0..6).map(lead::order).collect::<Vec<_>>();
            assert!(choices.iter().all(|c| shown.is_legal(c)));
            let features = (0..6).map(|i| lead::features(&view,i)).collect::<Vec<_>>();
            let mut rng = BattleRng::new(Seed::fast(9));
            let choice = policy.decide(&view, &shown, &mut rng).unwrap();
            assert!(matches!(choice, Choice::Team(_)) && choices.contains(&choice));
            let Choice::Team(sorted) = SpeedReserves(&policy).decide(&view, &shown, &mut rng).unwrap()
                else { panic!("missing team order") };
            let Choice::Team(original) = choice else { unreachable!() };
            assert_eq!(sorted[0], original[0]);
            assert!(sorted[1..].windows(2).all(|p| own.mons[p[0] as usize].stats[4] >= own.mons[p[1] as usize].stats[4]));
            (features, choice, rng.next_u32())
        };
        assert_eq!(decide(false), decide(true));
    }
}
