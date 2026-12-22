use super::{Manifest, OPPONENT_MASK, Shard, SideId, SpeedReserves, Team, Teams, Trial,
    compose, hex, lead, lower_at, pair, prior_rosters, roster};
use pikapro::{BattleRng, Choice, LegalActions, Request, data::SpeciesId};
use pikapro_view::PlayerView;
use porygon::{Runner, agent::Agent, agents::Heuristic, contract::Fnv1a, exchange::Exchange, play_verified};
use std::{collections::HashSet, fs, io::{BufWriter, Write}, path::Path, sync::OnceLock};

type Result<T> = std::result::Result<T, String>;
type Matrix = [[u8; 6]; 6];
const BASE: &str = include_str!("../../tests/fixtures/exchange48.txt");
pub(super) const LEAD: &str = include_str!("../../tests/fixtures/lead48.txt");
const HEADS: [&str; 3] = ["fast", "unknown", "mixed"];
pub(super) const PAIRS: usize = 8192;
pub(super) const TRAIN: u64 = 452198400;
pub(super) const TEST: u64 = 455475200;

struct Preview {
    features: [lead::Row; 6],
    speed: usize,
    incumbent: usize,
    learned: Option<[usize; 3]>,
}

struct Policies<'a> {
    base: &'a Exchange,
    incumbent: &'a lead::Lead,
    learned: Option<&'a [lead::Lead; 3]>,
}

struct Fixed<'a> {
    slot: u8,
    policies: &'a Policies<'a>,
    preview: &'a OnceLock<Preview>,
}

impl Agent for Fixed<'_> {
    fn name(&self) -> &str { "fixed-lead" }

    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        if !matches!(legal.request(), Request::TeamPreview { bring: 6 }) {
            return self.policies.base.decide(v, legal, rng);
        }
        if self.preview.get().is_none() {
            let first = |p: &dyn Agent| match p.decide(v, legal, &mut rng.clone())? {
                Choice::Team(order) if legal.is_legal(&Choice::Team(order)) => Some(order[0] as usize),
                _ => None,
            };
            self.preview.set(Preview {
                features: std::array::from_fn(|i| lead::features(v, i)),
                speed: first(&Heuristic)?,
                incumbent: first(self.policies.incumbent)?,
                learned: match self.policies.learned {
                    Some([a,b,c]) => Some([first(a)?, first(b)?, first(c)?]),
                    None => None,
                },
            }).ok()?;
        }
        Some(lead::order(self.slot))
    }
}

pub(super) struct Draw {
    pub(super) seed: u64,
    pub(super) source: &'static str,
    pub(super) teams: [Team; 2],
}

struct Grid {
    seed: u64,
    openings: [Preview; 2],
    points: Matrix,
    digest: [u8; 32],
}

fn grid(draw: &Draw, policies: &Policies<'_>) -> Result<Grid> {
    let previews = [OnceLock::new(), OnceLock::new()];
    let mut points = [[0; 6]; 6];
    let mut digest = Fnv1a::new();
    for (i, row) in points.iter_mut().enumerate() {
        for (j, entry) in row.iter_mut().enumerate() {
            let [a,b] = [0,1].map(|side| Fixed { slot: [i,j][side] as u8, policies, preview: &previews[side] });
            let players = [SpeedReserves(&a), SpeedReserves(&b)];
            let game = play_verified(&Runner::new([&players[0], &players[1]]), draw.teams.clone(), draw.seed)
                .map_err(|e| format!("{} leads {i},{j}: {e}", draw.seed))?;
            *entry = game.winner.map_or(1, |seat| 2 * u8::from(seat == SideId::P1));
            let name = format!("speed-reserves/{}/{i}/{j}", policies.base.name());
            let manifest = Manifest::gen9ou(draw.source, name);
            let tape = Shard::new(&manifest, draw.seed, false, game.outcome, game.turns, game.decisions);
            digest.write(&tape.encode());
        }
    }
    let [a,b] = previews.map(OnceLock::into_inner);
    Ok(Grid { seed: draw.seed, openings: [a.ok_or("no p1 preview")?, b.ok_or("no p2 preview")?],
              points, digest: digest.digest() })
}

fn groups(draws: &[Draw], policies: &Policies<'_>) -> Result<Vec<Grid>> {
    std::thread::scope(|scope| {
        let jobs = draws.chunks(draws.len().div_ceil(4)).map(|chunk| scope.spawn(move || {
            chunk.iter().map(|draw| grid(draw, policies)).collect::<Result<Vec<_>>>()
        })).collect::<Vec<_>>();
        let mut games = Vec::new();
        for job in jobs { games.extend(job.join().map_err(|_| "opening worker failed")??); }
        Ok(games)
    })
}

fn response(points: &Matrix, side: usize, slot: usize, fast: usize) -> [u8; 2] {
    let score = |j: usize| if side == 0 { points[slot][j] } else { 2 - points[j][slot] };
    [6 * score(fast), (0..6).map(score).sum()]
}

fn fit(grids: &[Grid]) -> [lead::Row; 3] {
    let mut gram = [[0.;16];16];
    let mut rhs = [[0.;16];3];
    for g in grids {
        for side in 0..2 {
            let features = &g.openings[side].features;
            let fast = g.openings[1-side].speed;
            let mean: lead::Row = std::array::from_fn(|i| features.iter().map(|f| f[i]).sum::<f64>() / 6.);
            let labels: [[f64;3];6] = std::array::from_fn(|i| {
                let [a,b] = response(&g.points, side, i, fast).map(|x| f64::from(x) / 12.);
                [a, b, (a+b)/2.]
            });
            let center: [f64;3] = std::array::from_fn(|i| labels.iter().map(|r| r[i]).sum::<f64>() / 6.);
            for (row, ys) in features.iter().zip(labels) {
                let x: lead::Row = std::array::from_fn(|i| row[i] - mean[i]);
                for i in 0..16 {
                    for j in 0..16 { gram[i][j] += x[i] * x[j]; }
                    for k in 0..3 { rhs[k][i] += x[i] * (ys[k]-center[k]); }
                }
            }
        }
    }
    rhs.map(|y| {
        let mut w = [0.;16];
        for _ in 0..160 {
            let gradient: lead::Row = std::array::from_fn(|i| {
                y[i] - gram[i].iter().zip(w).map(|(a,b)| a*b).sum::<f64>()
            });
            for i in 0..16 { w[i] += gradient[i] / (12 * grids.len()) as f64 - 0.001*w[i]; }
        }
        w
    })
}

pub(super) fn generate(sets: &Teams, uniform: &Teams, seed: u64, pool: &str) -> Result<Option<Draw>> {
    let (teams, source) = match pool {
        "sets" => (pair(sets, seed)?, "pikapro-teams:sets"),
        "uniform" => (pair(uniform, seed)?, "pikapro-teams:uniform"),
        "hybrid" => {
            let Some(a) = compose(sets, uniform, seed)? else { return Ok(None); };
            let Some(b) = compose(sets, uniform, seed ^ OPPONENT_MASK)? else { return Ok(None); };
            ([a,b], "porygon:interleaved-sets-uniform")
        }
        _ => return Err("unknown opening pool".into()),
    };
    Ok(Some(Draw { seed, source, teams }))
}

pub(super) fn draw(sets: &Teams, uniform: &Teams, seen: &mut HashSet<Vec<SpeciesId>>,
        first: u64, label: &str, size: usize) -> Result<Vec<Draw>> {
    let mut draws = Vec::with_capacity(size);
    for seed in first..first+16384 {
        let pool = if label != "train" { label } else if seed % 2 == 0 { "sets" } else { "uniform" };
        let Some(d) = generate(sets, uniform, seed, pool)? else { continue; };
        for team in &d.teams {
            if !seen.insert(roster(team)) { return Err(format!("repeated roster at {seed}")); }
        }
        draws.push(d);
        if draws.len() == size { return Ok(draws); }
    }
    Err(format!("insufficient {label} draws"))
}

fn slots(p: &Preview) -> Vec<usize> {
    let mut order = vec![p.speed, p.incumbent];
    if let Some(heads) = p.learned { order.extend(heads); }
    order
}

fn write(out: &mut impl Write, label: &str, games: &[Grid]) -> std::io::Result<()> {
    for game in games {
        write!(out, "{label}\t{}\t{}\t", game.seed, hex(&game.digest))?;
        for p in game.points.iter().flatten() { write!(out, "{p}")?; }
        for preview in &game.openings {
            write!(out, "\t")?;
            for i in slots(preview) { write!(out, "{}", i+1)?; }
        }
        writeln!(out)?;
    }
    Ok(())
}

fn compare(out: &mut impl Write, label: &str, games: &[Grid]) -> std::io::Result<()> {
    let mut scores = [[0usize;2];5];
    let mut hist = [[0usize;49];6];
    let mut effect = [0usize;97];
    let contrasts = [(1,0,0),(1,0,1),(4,1,0),(4,1,1),(2,3,0),(3,2,1)];
    for g in games {
        let mut paired = [[0usize;2];5];
        for side in 0..2 {
            let fast = g.openings[1-side].speed;
            let heads = slots(&g.openings[side]);
            assert_eq!(heads.len(), 5);
            for (k,slot) in heads.into_iter().enumerate() {
                for (i,value) in response(&g.points, side, slot, fast).into_iter().enumerate() {
                    paired[k][i] += value as usize;
                    scores[k][i] += value as usize;
                }
            }
        }
        for (h,(a,b,j)) in hist.iter_mut().zip(contrasts) {
            h[24 + paired[a][j] - paired[b][j]] += 1;
        }
        effect[48 + paired[1][0]+paired[0][1] - paired[0][0]-paired[1][1]] += 1;
    }
    let names = ["speed", "lead48", "fast", "unknown", "mixed"];
    let rate = |i: usize, j: usize| scores[i][j] as f64 / (24*games.len()) as f64;
    for (h,(a,b,j)) in hist.iter().zip(contrasts) {
        let delta = rate(a,j)-rate(b,j);
        let response = HEADS[j];
        writeln!(out, "{label}\t{response}\t{}\t{}\t{}\t{:.8}\t{:.8}\t{delta:.8}\t{:.8}\t{h:?}",
            names[a], names[b], games.len(), rate(a,j), rate(b,j), lower_at(h,420.))?;
    }
    let a = rate(1,0)-rate(0,0);
    let b = rate(1,1)-rate(0,1);
    writeln!(out, "{label}\tinteraction\tfast-gain\tunknown-gain\t{}\t{a:.8}\t{b:.8}\t{:.8}\t{:.8}\t{effect:?}",
        games.len(), a-b, 2.*lower_at(&effect,420.))?;
    Ok(())
}

pub(super) fn exclusions(sets: &Teams, uniform: &Teams) -> Result<HashSet<Vec<SpeciesId>>> {
    let mut seen = prior_rosters(sets, uniform, Trial::Order)?;
    for (i,label) in ["sets","sets","uniform","uniform","hybrid","hybrid"].into_iter().enumerate() {
        draw(sets, uniform, &mut seen, 222822400 + 32768*i as u64, label, 4096)?;
    }
    Ok(seen)
}

fn experiment(dir: &Path) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let sets = Teams::gen9ou_sets()?;
    let uniform = Teams::gen9ou_uniform()?;
    let mut seen = exclusions(&sets, &uniform)?;
    let base = Exchange::decode(BASE)?;
    let incumbent = lead::Lead::decode(LEAD)?;
    let mut policies = Policies { base: &base, incumbent: &incumbent, learned: None };
    let mut matrices = BufWriter::new(fs::File::create_new(dir.join("matrices.tsv"))?);
    writeln!(matrices, "pool\tseed\tchecksum\ttwice_p1_points\tp1_slots\tp2_slots")?;
    let mut scores = fs::File::create_new(dir.join("comparisons.tsv"))?;
    writeln!(scores, "pool\tresponse\ta\tb\tdraws\tscore_a\tscore_b\tdelta\tlower\thistogram")?;
    let train = draw(&sets, &uniform, &mut seen, TRAIN, "train", PAIRS)?;
    let grids = groups(&train, &policies)?;
    write(&mut matrices, "train", &grids)?;
    let mut models = Vec::new();
    for (name, w) in HEADS.into_iter().zip(fit(&grids)) {
        let policy = lead::Lead::new(Exchange::decode(BASE)?, w);
        let text = format!("{} {}\n{BASE}", policy.name(), w.map(|x| x.to_string()).join(" "));
        models.push(lead::Lead::decode(&text)?);
        fs::write(dir.join(format!("{name}.txt")), text)?;
    }
    let models = models.try_into().map_err(|_| "wrong head count")?;
    policies.learned = Some(&models);
    eprintln!("fit {} grids", grids.len());
    for (i,label) in ["sets","uniform","hybrid"].into_iter().enumerate() {
        let draws = draw(&sets, &uniform, &mut seen, TEST + 32768*i as u64, label, PAIRS)?;
        let games = groups(&draws, &policies)?;
        write(&mut matrices, label, &games)?;
        compare(&mut scores, label, &games)?;
        eprintln!("{label} {} grids through {}", games.len(), games.last().ok_or("empty population")?.seed);
    }
    matrices.flush()?;
    eprintln!("distinct rosters including exclusions {}", seen.len());
    Ok(())
}

pub(super) fn run(dir: &Path) -> Result<()> {
    publish(dir, experiment)
}

pub(super) fn publish<T>(dir: &Path,
    run: impl FnOnce(&Path) -> std::result::Result<T, Box<dyn std::error::Error>>) -> Result<T> {
    if dir.try_exists().map_err(|e| e.to_string())? { return Err(format!("{dir:?} exists")); }
    let stage = dir.with_file_name(format!(".transfer-{}.pending", std::process::id()));
    fs::create_dir(&stage).map_err(|e| e.to_string())?;
    let result = run(&stage).and_then(|value| {
        fs::rename(&stage, dir)?;
        Ok(value)
    });
    if result.is_err() { fs::remove_dir_all(&stage).map_err(|e| e.to_string())?; }
    result.map_err(|e| e.to_string())
}

#[test]
fn responses_use_the_other_seats_fast_slot_and_average_draws() {
    let mut matrix = [[1;6];6];
    matrix[1][4] = 2;
    matrix[2][4] = 0;
    assert_eq!(response(&matrix,0,1,4), [12,7]);
    assert_eq!(response(&matrix,1,4,1), [0,6]);
    assert_eq!(response(&matrix,1,4,2), [12,6]);
    assert_eq!(response(&matrix,0,2,4), [0,5]);
    assert_eq!(response(&matrix,1,0,2), [6,6]);
}

#[test]
fn fitting_is_centered_and_mixture_is_linear() {
    let sample = |points| Grid { seed: 1, points, digest: [0;32],
        openings: [0,1].map(|_| Preview {
            features: std::array::from_fn(|i| {
                let mut row = [0.;16];
                row[0] = f64::from(i == 1);
                row[1] = 1.;
                row
            }),
            speed: 2, incumbent: 1, learned: None,
        }),
    };
    assert_eq!(fit(&[sample([[2;6];6])]), [[0.;16];3]);
    let mut matrix = [[1;6];6];
    matrix[1][2] = 2;
    matrix[2][1] = 0;
    let [fast, other, mixed] = fit(&[sample(matrix)]);
    assert!(fast[0] > other[0] && other[0] > 0.);
    assert!((mixed[0] - (fast[0]+other[0])/2.).abs() < 1e-12);
    assert_eq!(mixed[1], 0.);
}

#[test]
fn choices_are_frozen_before_replaying_the_counterfactuals() {
    let source = Teams::gen9ou_sets().unwrap();
    let seed = 206438400;
    let draw = Draw { seed, source: "pikapro-teams:sets", teams: pair(&source, seed).unwrap() };
    let base = Exchange::decode(BASE).unwrap();
    let incumbent = lead::Lead::decode(LEAD).unwrap();
    let mut policies = Policies { base: &base, incumbent: &incumbent, learned: None };
    let training = grid(&draw, &policies).unwrap();
    let heads = HEADS.map(|_| lead::Lead::decode(LEAD).unwrap());
    policies.learned = Some(&heads);
    let holdout = grid(&draw, &policies).unwrap();
    assert_eq!(holdout.points, training.points);
    assert_eq!(holdout.digest, training.digest);
    for p in &holdout.openings { assert_eq!(p.learned, Some([p.incumbent;3])); }
    let mut report = Vec::new();
    compare(&mut report, "test", &[holdout]).unwrap();
    let text = String::from_utf8(report).unwrap();
    assert_eq!(text.lines().count(), 7);
    for line in text.lines().skip(2).take(4) { assert_eq!(line.split('\t').nth(7), Some("0.00000000")); }
}
