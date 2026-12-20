//! Fixed-seed population optimization on paired terminal scores.
use pikapro::{BattleRng, Format, Seed, SideId, Team, data::Stat};
use porygon::{Runner, Teams, agent::Agent, agents::Heuristic, contract::{stream_seed, Stream},
    play_verified, policy::{Policy, Weights, DIM}, teams::OPPONENT_MASK};

const MEMBERS: usize = 24;
const PAIRS: usize = 48;
const EPOCHS: usize = 64;
const START: u64 = 32_768_000;

type Match = (u64, [Team; 2]);

fn batch(source: &Teams, next: &mut u64, size: usize, start: u64) -> Result<Vec<Match>, String> {
    let mut games = Vec::new();
    while games.len() < size {
        let seed = *next;
        *next += 1;
        if seed >= start + 16384 { return Err("training domain exhausted".into()); }
        let teams = [source.generate(stream_seed(seed, Stream::Teams))?,
            source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?];
        let dex = Format::gen9_ou().dex;
        if teams.iter().all(|t| t.sets.iter().filter(|s|
            dex.species(s.species).base_stats[Stat::Spe] >= 100).count() < 3) {
            games.push((seed, teams));
        }
    }
    Ok(games)
}

fn fitness(candidate: &dyn Agent, opponent: &dyn Agent, games: &[Match]) -> Result<usize, String> {
    let mut points = 0;
    for (seed, teams) in games {
        for side in SideId::BOTH {
            let players: [&dyn Agent; 2] = if side == SideId::P1 {
                [candidate, opponent]
            } else { [opponent, candidate] };
            let game = play_verified(&Runner::new(players), teams.clone(), *seed)
                .map_err(|e| format!("{seed} {side:?} {e}"))?;
            points += match game.winner {
                None => 1,
                Some(s) if s == side => 2,
                _ => 0,
            };
        }
    }
    Ok(points)
}

fn generation<const N: usize, A: Agent>(
    center: [f64; N], scale: f64, rng: &mut BattleRng, games: &[Match],
    opponent: &dyn Agent, build: impl Fn([f64; N]) -> Result<A, String> + Sync,
) -> Result<([f64; N], usize), String> {
    let mut population = Vec::new();
    for _ in 0..MEMBERS/2 {
        let noise: [f64; N] = std::array::from_fn(|_| {
            (f64::from(rng.random(2001)) - 1000.) * scale / 1000.
        });
        for sign in [-1., 1.] {
            population.push(std::array::from_fn(|i| center[i] + sign * noise[i]));
        }
    }
    let mut ranked = std::thread::scope(|scope| {
        let build = &build;
        let jobs: Vec<_> = population.chunks(3).map(|group| scope.spawn(move || {
            group.iter().map(|&w| fitness(&build(w)?, opponent, games).map(|s| (s, w)))
                .collect::<Result<Vec<_>, String>>()
        })).collect();
        let mut results = Vec::new();
        for job in jobs { results.extend(job.join().map_err(|_| "worker panic")??); }
        Ok::<_, String>(results)
    })?;
    ranked.sort_by_key(|r| std::cmp::Reverse(r.0));
    Ok((std::array::from_fn(|i| ranked[..6].iter().map(|r| r.1[i]).sum::<f64>() / 6.), ranked[0].0))
}

fn tune(path: &str, epochs: usize, stream: u64, mixed: bool) -> Result<(), String> {
    use porygon::{student::Student, contract::Fnv1a};
    if !(1..=64).contains(&epochs) { return Err("expected 1..64 epochs".into()); }
    let initial = Student::decode(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)?;
    let source = Teams::gen9ou_sets()?;
    let historical = Policy::new(epoch64()?);
    if !(1..=3).contains(&stream) { return Err("expected stream 1..3".into()); }
    let offset = 32768 * (stream - 1);
    let mut rng = BattleRng::new(Seed::fast(82411 + offset));
    let start = if mixed { 173_670_400 } else { 134_348_800 } + offset;
    let uniform = mixed.then(Teams::gen9ou_uniform).transpose()?;
    let mut next = start;
    let mut center = initial.head();
    let mut provenance = Fnv1a::new();
    provenance.write(include_bytes!("evolve.rs"));
    provenance.write(initial.name().as_bytes());
    provenance.write(historical.name().as_bytes());
    provenance.write(&stream.to_be_bytes());
    for epoch in 1..=epochs {
        let source = uniform.as_ref().filter(|_| epoch % 2 == 0).unwrap_or(&source);
        let games = batch(source, &mut next, PAIRS, start)?;
        for (seed, _) in &games {
            let label = if mixed && epoch % 2 == 0 { "pikapro-teams:uniform" } else { "pikapro-teams:sets" };
            provenance.write(&porygon::Manifest::gen9ou(label, "tune").hash());
            provenance.write(&seed.to_be_bytes());
        }
        let build = |weights| Student::decode(&initial.tuned(weights, provenance.digest())?);
        let current = build(center)?;
        let opponent: &dyn Agent = match epoch % 3 {
            1 => &Heuristic, 2 => &historical, _ => &current,
        };
        let (updated, best) = generation(center, 0.32 / (1. + epoch as f64 / 32.),
            &mut rng, &games, opponent, build)?;
        center = updated;
        eprintln!("epoch {epoch} next {next} best {best}/{}", PAIRS*4);
    }
    print!("{}", initial.tuned(center, provenance.digest())?);
    Ok(())
}

fn exchange(path: &str, epochs: usize) -> Result<(), String> {
    use porygon::{exchange::{Exchange, INITIAL}, student::Student};
    if !(1..=64).contains(&epochs) { return Err("expected 1..64 epochs".into()); }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let student = Student::decode(&text)?;
    let historical = Policy::new(epoch64()?);
    let sets = Teams::gen9ou_sets()?;
    let uniform = Teams::gen9ou_uniform()?;
    let mut rng = BattleRng::new(Seed::fast(19033));
    let start = 190_054_400;
    let mut next = start;
    let mut center = INITIAL;
    let build = |w| Ok(Exchange::new(student.clone(), w));
    for epoch in 1..=epochs {
        let mut games = batch(&sets, &mut next, PAIRS/2, start)?;
        games.extend(batch(&uniform, &mut next, PAIRS/2, start)?);
        let current = build(center)?;
        let opponent: &dyn Agent = match epoch % 4 {
            1 => &Heuristic, 2 => &historical, 3 => &student, _ => &current,
        };
        let (updated, best) = generation(center, 0.18 / (1. + epoch as f64 / 32.),
            &mut rng, &games, opponent, build)?;
        center = updated;
        eprintln!("epoch {epoch} next {next} best {best}/{}", PAIRS*4);
    }
    let model = format!("{} {}\n{text}", build(center)?.name(), center.map(|x| x.to_string()).join(" "));
    Exchange::decode(&model)?;
    print!("{model}");
    Ok(())
}

fn synthetic() -> Result<(), String> {
    use porygon::{contract::Fnv1a, student::{Example, Student}};
    use std::sync::Mutex;
    struct Teacher(Policy, Mutex<Vec<Example>>);
    impl Agent for Teacher {
        fn name(&self) -> &str { self.0.name() }
        fn decide(&self, v: &pikapro_view::PlayerView<'_>, legal: &pikapro::LegalActions,
                  rng: &mut BattleRng) -> Option<pikapro::Choice> {
            let choice = self.0.decide(v, legal, rng)?;
            if let Some(example) = Example::new(v, legal, choice) {
                self.1.lock().ok()?.push(example);
            }
            Some(choice)
        }
    }
    let teacher = Teacher(Policy::new(epoch64()?), Mutex::default());
    let sets = Teams::gen9ou_sets()?;
    let uniform = Teams::gen9ou_uniform()?;
    let mut provenance = Fnv1a::new();
    provenance.write(include_bytes!("evolve.rs"));
    for seed in 183_500_800..183_501_312 {
        let (source, label) = if seed % 2 == 0 { (&sets, "sets") } else { (&uniform, "uniform") };
        let teams = [source.generate(stream_seed(seed, Stream::Teams))?,
            source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?];
        provenance.write(&porygon::Manifest::gen9ou(label, teacher.name()).hash());
        provenance.write(&seed.to_be_bytes());
        fitness(&teacher, &Heuristic, &[(seed, teams)])?;
    }
    let mut samples = teacher.1.into_inner().map_err(|_| "teacher lock")?;
    eprintln!("synthetic decisions={}", samples.len());
    print!("{}", Student::fit(&mut samples, true, provenance.digest())?);
    Ok(())
}

fn emit(weights: Weights) {
    println!("{} {}", Policy::new(weights).name(), weights.map(|x| x.to_string()).join(" "));
}

fn epoch64() -> Result<Weights, String> {
    let mut fields = include_str!("../tests/fixtures/epoch64.txt").split_whitespace();
    let name = fields.next().ok_or("missing checkpoint name")?;
    let mut weights: Weights = [0.; DIM];
    for w in &mut weights {
        *w = fields.next().ok_or("missing weight")?.parse().map_err(|_| "bad weight")?;
    }
    if fields.next().is_some() || Policy::new(weights).name() != name {
        return Err("checkpoint drift".into());
    }
    Ok(weights)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Track { Replica, League }

fn main() -> Result<(), String> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.iter().any(|s| matches!(s.as_str(), "-h" | "--help")) {
        println!("evolve                         Train the original 64 epochs
evolve tune MODEL EPOCHS [STREAM]  Optimize the student head for 1..64 epochs.
evolve leads MODEL                Fit lead values from six paired continuations per team.
evolve contrast                   Fit choices that flipped the outcome at the first disagreement.
evolve preference                 Restrict training to the two tested actions.
evolve synthetic                  Fit epoch 64 on 512 mixed pairs and print the model.
evolve exchange MODEL EPOCHS      Fit exchange weights on mixed pairs, 1..64 epochs.
evolve mixed MODEL EPOCHS [STREAM] Alternate sets and uniform generators, 1..64 epochs.
                                  Use stream 1 (default), 2 or 3. Print the model to stdout.
evolve replica INDEX DIRECTORY Resume or start independent stream 1, 2 or 3
evolve league INDEX DIRECTORY  Continue epoch 64 against historical and current opponents
evolve moves|tera|switches|all Emit epoch 64 without the named coefficients
Example: evolve replica 1 replica-1 > models
Each successful run prints all completed model lines, including resumed epochs.");
        return Ok(());
    }
    if let [mode, path] = args.as_slice() && mode == "leads" { return train_leads(path); }
    if args == ["contrast"] { return contrast::fit(false); }
    if args == ["preference"] { return contrast::fit(true); }
    if args == ["synthetic"] { return synthetic(); }
    if let [mode, path, count] = args.as_slice() && mode == "exchange" {
        return exchange(path, count.parse().map_err(|_| "invalid epoch count")?);
    }
    if let [mode, path, count, rest @ ..] = args.as_slice() && matches!(mode.as_str(), "tune" | "mixed") {
        let stream = match rest {
            [] => 1,
            [index] => index.parse().map_err(|_| "invalid stream")?,
            _ => return Err("expected tune MODEL EPOCHS [STREAM]".into()),
        };
        return tune(path, count.parse().map_err(|_| "invalid epoch count")?, stream, mode == "mixed");
    }
    let track = if args.first().is_some_and(|s| s == "league") { Track::League } else { Track::Replica };
    if !args.is_empty() && args[0] != "replica" && track != Track::League {
        let remove = match args.as_slice() {
            [group] => match group.as_str() {
                "moves" => 0..8,
                "tera" => 8..13,
                "switches" => 13..DIM,
                "all" => 0..DIM,
                _ => return Err("expected moves, tera, switches or all to ablate".into()),
            },
            _ => return Err("expected one ablation group".into()),
        };
        let mut weights = epoch64()?;
        weights[remove].fill(0.);
        emit(weights);
        return Ok(());
    }
    let replica = if args.is_empty() { None } else {
        if args.len() != 3 { return Err("expected replica INDEX DIRECTORY".into()); }
        let index: u64 = args[1].parse().map_err(|_| "bad replica index")?;
        if !(1..=3).contains(&index) { return Err("replica index must be 1..3".into()); }
        Some((index, std::path::PathBuf::from(&args[2])))
    };
    train(replica, EPOCHS, PAIRS, track)
}

fn train(replica: Option<(u64, std::path::PathBuf)>, epochs: usize, pairs: usize, track: Track) -> Result<(), String> {
    let start = replica.as_ref().map_or(START, |(index, _)| 42_598_400 + (index - 1) * 32768);
    let rng_seed = replica.as_ref().map_or(79193, |(index, _)| 79193 + index * 32768);
    let source = Teams::gen9ou_sets()?;
    let mut rng = BattleRng::new(Seed::fast(rng_seed));
    let historical = Policy::new(epoch64()?);
    let mut center = match track {
        Track::Replica => [0.; DIM],
        Track::League => epoch64()?,
    };
    let mut next = start;
    let mut completed = 0;
    let provenance = if replica.is_some() {
        format!("{}-{track:?}", executable_fingerprint()?)
    } else { String::new() };
    if let Some((index, directory)) = &replica {
        std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
        for epoch in 1..=epochs {
            let path = directory.join(format!("epoch-{epoch:02}.txt"));
            if !path.exists() { break; }
            let data = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let (payload, digest) = data.trim_end().rsplit_once(' ').ok_or("missing checkpoint digest")?;
            if checksum(payload) != digest { return Err("checkpoint checksum mismatch".into()); }
            let mut fields = payload.split_whitespace();
            let expected = format!("porygon-evolve-v1 {provenance} {index} {epoch} {pairs}");
            let header = (0..5).map(|_| fields.next().unwrap_or("")).collect::<Vec<_>>().join(" ");
            if header != expected { return Err("checkpoint provenance mismatch".into()); }
            next = fields.next().ok_or("missing next seed")?.parse().map_err(|_| "bad next seed")?;
            if next < start || next > start + 16384 { return Err("checkpoint seed outside domain".into()); }
            for weight in &mut center {
                *weight = fields.next().ok_or("missing weight")?.parse().map_err(|_| "bad weight")?;
                if !weight.is_finite() { return Err("nonfinite checkpoint weight".into()); }
            }
            if fields.next().is_some() { return Err("extra checkpoint data".into()); }
            completed = epoch;
            emit(center);
        }
        if ((completed + 2)..=EPOCHS).any(|epoch| directory.join(format!("epoch-{epoch:02}.txt")).exists()) {
            return Err("checkpoint gap".into());
        }
    }
    for _ in 0..completed * (MEMBERS / 2) * DIM { rng.random(2001); }
    for epoch in completed + 1..=epochs {
        let games = batch(&source, &mut next, pairs, start)?;
        let champion = Policy::new(center);
        let opponent: &dyn Agent = match (track, epoch % 3) {
            (_, 1) => &Heuristic,
            (Track::League, 2) => &historical,
            _ => &champion,
        };
        let scale = 0.25 / (1. + epoch as f64 / 32.);
        let (updated, best) = generation(center, scale, &mut rng, &games, opponent, |w| Ok(Policy::new(w)))?;
        center = updated;
        eprintln!("epoch {epoch} next {next} best {best}/{}", pairs * 4);
        emit(center);
        if let Some((index, directory)) = &replica {
            use std::io::Write;
            let path = directory.join(format!("epoch-{epoch:02}.txt"));
            let (temporary, mut file) = (0..10000).find_map(|attempt| {
                let temporary = directory.join(format!(".epoch-{epoch:02}-{}-{attempt}.tmp", std::process::id()));
                match std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary) {
                    Ok(file) => Some(Ok((temporary, file))),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(e) => Some(Err(e.to_string())),
                }
            }).ok_or("temporary checkpoint namespace exhausted")??;
            let result = (|| -> Result<(), String> {
                let payload = format!("porygon-evolve-v1 {provenance} {index} {epoch} {pairs} {next} {}",
                    center.map(|x| x.to_string()).join(" "));
                writeln!(file, "{payload} {}", checksum(&payload)).map_err(|e| e.to_string())?;
                file.sync_all().map_err(|e| e.to_string())?;
                std::fs::hard_link(&temporary, &path).map_err(|e| e.to_string())?;
                Ok(())
            })();
            let cleanup = std::fs::remove_file(temporary).map_err(|e| e.to_string());
            result?;
            cleanup?;
        }
    }
    Ok(())
}

#[test]
fn zero_weights_preserve_both_seats_and_tapes() {
    let source = Teams::gen9ou_sets().unwrap();
    let games = batch(&source, &mut START.clone(), 12, START).unwrap();
    let zero = Policy::new([0.; DIM]);
    for (seed, teams) in &games {
        let run = |p: &dyn Agent| Runner::new([p, p]).run(teams.clone(), *seed, None).unwrap();
        assert_eq!(run(&zero), run(&Heuristic));
    }
    assert_eq!(fitness(&zero, &Heuristic, &games).unwrap(), 2 * games.len());
}

fn checksum(payload: &str) -> String {
    let mut hash = porygon::contract::Fnv1a::new();
    hash.write(payload.as_bytes());
    porygon::shard::hex(&hash.digest())
}

fn executable_fingerprint() -> Result<u64, String> {
    use std::hash::{Hash, Hasher};
    let bytes = std::fs::read(std::env::current_exe().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hash);
    Ok(hash.finish())
}

#[test]
fn interrupted_replica_matches_fresh_training() {
    let root = std::env::temp_dir().join(format!("evolve-test-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let resumed = root.join("resumed");
    let fresh = root.join("fresh");
    train(Some((1, resumed.clone())), 1, 1, Track::Replica).unwrap();
    assert!(train(Some((1, resumed.clone())), 2, 1, Track::League).is_err());
    train(Some((1, resumed.clone())), 2, 1, Track::Replica).unwrap();
    train(Some((1, fresh.clone())), 2, 1, Track::Replica).unwrap();
    for epoch in 1..=2 {
        let name = format!("epoch-{epoch:02}.txt");
        assert_eq!(std::fs::read(resumed.join(&name)).unwrap(), std::fs::read(fresh.join(&name)).unwrap());
    }
    assert!(train(Some((2, resumed)), 2, 1, Track::Replica).is_err());
    let checkpoint = fresh.join("epoch-02.txt");
    let data = std::fs::read_to_string(&checkpoint).unwrap();
    std::fs::write(checkpoint, data.replacen(" 0.", " 1.", 1)).unwrap();
    assert!(train(Some((1, fresh)), 2, 1, Track::Replica).is_err());
    std::fs::remove_dir_all(root).unwrap();
}

#[path = "arena/lead.rs"]
mod lead;
#[path = "arena/contrast.rs"]
mod contrast;

struct ForcedLead<'a> {
    policy: &'a dyn Agent,
    slot: u8,
    features: std::sync::OnceLock<lead::Row>,
}

impl Agent for ForcedLead<'_> {
    fn name(&self) -> &str { "forced-preview" }
    fn decide(&self, v: &pikapro_view::PlayerView<'_>, legal: &pikapro::LegalActions,
              rng: &mut BattleRng) -> Option<pikapro::Choice> {
        if matches!(legal.request(), pikapro::Request::TeamPreview { bring: 6 }) {
            self.features.get_or_init(|| lead::features(v, self.slot.into()));
            return Some(lead::order(self.slot));
        }
        self.policy.decide(v, legal, rng)
    }
}

fn train_leads(path: &str) -> Result<(), String> {
    use porygon::exchange::Exchange;
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let policy = Exchange::decode(&text)?;
    let historical = Policy::new(epoch64()?);
    let sets = Teams::gen9ou_sets()?;
    let uniform = Teams::gen9ou_uniform()?;
    let collect = |chunk: u64| -> Result<Vec<(lead::Row, f64)>, String> {
        let mut data = Vec::new();
        let start = 206_438_400 + chunk * 2048;
        for seed in start..start+2048 {
            let source = if seed % 2 == 0 { &sets } else { &uniform };
            let pair = [source.generate(stream_seed(seed, Stream::Teams))?,
                source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?];
            let seat = SideId::BOTH[((seed/2)%2) as usize];
            let random = ForcedLead { policy: &policy, slot: ((seed/16)%6) as u8, features: Default::default() };
            let opponent: &dyn Agent = match (seed/4)%4 {
                0 => &historical, 1 => &Heuristic, _ => &random,
            };
            let mut group = Vec::new();
            for slot in 0..6 {
                let forced = ForcedLead { policy: &policy, slot, features: Default::default() };
                let mut players = [&forced as &dyn Agent, opponent];
                if seat == SideId::P2 { players.swap(0,1); }
                let game = play_verified(&Runner::new(players), pair.clone(), seed)
                    .map_err(|e| format!("seed {seed} lead {slot}: {e}"))?;
                group.push((forced.features.into_inner().ok_or("missing preview")?,
                    game.winner.map_or(0.5, |winner| f64::from(winner == seat))));
            }
            let mean = group.iter().map(|(_, y)| y).sum::<f64>() / 6.;
            let center: lead::Row = std::array::from_fn(|i| group.iter().map(|(x,_)| x[i]).sum::<f64>()/6.);
            for (row, y) in group {
                data.push((std::array::from_fn(|i| row[i]-center[i]), y-mean));
            }
        }
        Ok(data)
    };
    let data = std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..8).map(|i| scope.spawn(move || collect(i))).collect();
        let mut data = Vec::new();
        for job in jobs { data.extend(job.join().map_err(|_| "lead worker failed")??); }
        Ok::<_, String>(data)
    })?;
    let mut w: lead::Row = [0.;16];
    for _ in 0..160 {
        let mut g = [0.;16];
        for (row, y) in &data {
            let error = y - row.iter().zip(w).map(|(x,b)| x*b).sum::<f64>();
            for i in 0..16 { g[i] += row[i] * error; }
        }
        for i in 0..16 { w[i] += g[i]/data.len() as f64 - 0.001*w[i]; }
    }
    let model = format!("{} {}\n{text}", lead::Lead::new(policy, w).name(), w.map(|x| x.to_string()).join(" "));
    lead::Lead::decode(&model)?;
    print!("{model}");
    Ok(())
}
