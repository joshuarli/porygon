use super::{Agent, BattleRng, Choice, Fnv1a, LegalActions, Manifest, PlayerView, Projection,
    Range, Request, Result, Runner, SideId, TEACHER, TEST, TRAIN, Teams,
    checksum, continuations, format_choice, hex, identity, interrupt, menu};
use crate::intervention;
use pikapro::{Team, data::SpeciesId};
use porygon::student::{Example, Student};
use std::{collections::HashSet, fs, io::{BufRead, BufReader, Write}, path::Path, sync::Mutex};

#[derive(Clone, Copy)]
pub(super) enum Purpose<'a> {
    Check,
    Learn { soft: bool },
    Compare([&'a dyn Agent; 4]),
    Value(&'a Projection),
    #[cfg(porygon_leaf)]
    Recover,
    #[cfg(porygon_leaf)]
    Series(SideId),
    #[cfg(porygon_leaf)]
    Duel([u32;2]),
    #[cfg(porygon_leaf)]
    Contest { batches: [u32;2], retry: [u32;2], weights: [f64;2] },
    #[cfg(porygon_leaf)]
    Generation(Option<&'a Projection>),
    #[cfg(porygon_leaf)]
    Choices,
    #[cfg(porygon_leaf)]
    Roots(super::branches::Target),
    #[cfg(porygon_leaf)]
    Depth(&'a super::choices::Model),
    #[cfg(porygon_leaf)]
    Continuation(&'a super::branches::Prefix),
}

#[derive(Default)]
pub(super) struct Report {
    calls: usize,
    ns: u64,
    samples: usize,
    iterations: u64,
    partial: usize,
    forced: usize,
    fallback: usize,
    previews: usize,
    unsupported: usize,
    eligible: usize,
    examples: Vec<Example>,
    mass: [f64; 4],
    agreement: [usize; 4],
    pub(super) positions: Vec<super::value::Position>,
    pub(super) unavailable: usize,
    pub(super) outcome: Option<porygon::Outcome>,
    #[cfg(porygon_leaf)]
    pub(super) tape: Option<porygon::Shard>,
    #[cfg(porygon_leaf)]
    pub(super) meters: [super::series::Meter;2],
    #[cfg(porygon_leaf)]
    charges: Vec<(SideId,u64)>,
    #[cfg(porygon_leaf)]
    pub(super) timing: super::deadline::Game,
    #[cfg(porygon_leaf)]
    pub(super) choices: super::choices::Game,
    #[cfg(porygon_leaf)]
    pub(super) roots: super::branches::Positions,
    #[cfg(porygon_leaf)]
    scripted: [usize;2],
}

#[cfg(porygon_leaf)]
fn charge(charges: &mut Vec<(SideId,u64)>, side: SideId, retry: bool, ns: u64) -> Option<()> {
    if retry {
        let (previous,cpu)=charges.last_mut()?;
        if *previous!=side { return None; }
        *cpu=cpu.checked_add(ns)?;
    } else {
        charges.push((side,ns));
    }
    Some(())
}

struct Replay<'a> {
    seed: u64,
    rows: std::str::Split<'a, char>,
    report: Report,
    purpose: Purpose<'a>,
}

#[derive(Clone, Copy)]
enum Votes {
    Teacher,
    #[cfg(porygon_leaf)]
    Filter(bool),
    #[cfg(porygon_leaf)]
    Guarded(bool,u32,f64),
}

impl Votes {
    fn count(self) -> usize {
        match self {
            Self::Teacher => TEACHER.budget().0,
            #[cfg(porygon_leaf)]
            Self::Filter(normal) | Self::Guarded(normal,..) => if normal { 10 } else { 5 },
        }
    }

    fn batch(self,index: usize) -> (u32,f64) {
        match self {
            Self::Teacher => (TEACHER.iterations(index),1.),
            #[cfg(porygon_leaf)]
            Self::Filter(false) | Self::Guarded(false,..) => (crate::Policy::PacedVisits(10).iterations(index),1.),
            #[cfg(porygon_leaf)]
            Self::Filter(true) | Self::Guarded(true,..) if index<5 => (1000,1.),
            #[cfg(porygon_leaf)]
            Self::Filter(true) => (crate::Policy::PacedVisits(super::series::FOLLOW).iterations(index-5),3.),
            #[cfg(porygon_leaf)]
            Self::Guarded(true,n,weight) => (crate::Policy::PacedVisits(n).iterations(index-5),weight),
        }
    }
}

fn distribution(text: &str, n: usize, report: &mut Report, votes: Votes) -> Option<Vec<f64>> {
    let mut target = vec![0.; n];
    let mut samples = 0;
    let mut total = 0.;
    let mut truncated = false;
    if text.is_empty() { return None; }
    for row in text.split(';') {
        if truncated || samples >= votes.count() { return None; }
        let counts = row.split(',').map(str::parse::<u32>).collect::<std::result::Result<Vec<_>, _>>().ok()?;
        if counts.len() != n { return None; }
        let sum = counts.iter().try_fold(0u32, |x, &y| x.checked_add(y))?;
        let (expected,weight) = votes.batch(samples);
        if sum == 0 || !sum.is_multiple_of(100) || (expected != 0 && sum > expected) { return None; }
        truncated = !sum.is_multiple_of(1000) || (expected != 0 && sum < expected);
        if truncated {
            #[cfg(porygon_leaf)]
            if !matches!(votes,Votes::Guarded(..)) { return None; }
            #[cfg(not(porygon_leaf))]
            return None;
        }
        for (mass, visits) in target.iter_mut().zip(counts) {
            *mass += weight*f64::from(visits) / f64::from(sum);
        }
        total += weight;
        report.iterations = report.iterations.checked_add(sum.into())?;
        samples += 1;
    }
    report.samples += samples;
    for x in &mut target { *x /= total; }
    if truncated || samples < votes.count() { report.partial += 1; }
    Some(target)
}

fn action(text: &str, options: &[Choice], preview: bool) -> Option<Choice> {
    if preview {
        let order: [u8; 6] = text.strip_prefix("team ")?.as_bytes().try_into().ok()?;
        let mut sorted = order;
        sorted.sort_unstable();
        if sorted != *b"123456" { return None; }
        Some(Choice::team(&order.map(|i| i - b'1')))
    } else {
        options.iter().copied().find(|x| format_choice(x, 1) == text)
    }
}

impl Replay<'_> {
    fn next(&mut self, v: &PlayerView<'_>, legal: &LegalActions, rng: &BattleRng) -> Option<Choice> {
        let report = &mut self.report;
        report.calls += 1;
        let mut row = self.rows.next()?.split('|');
        let side = match row.next()? { "P1" => SideId::P1, "P2" => SideId::P2, _ => return None };
        if v.me != side { return None; }
        let preview = matches!(legal.request(), Request::TeamPreview { .. });
        let model = match self.purpose {
            Purpose::Value(engine) => Some(engine),
            #[cfg(porygon_leaf)]
            Purpose::Generation(model) => model,
            _ => None,
        };
        if !preview && !v.own.updated && let Some(engine) = model {
            if let Some(p) = super::value::project(engine, v, legal, self.seed, report.calls) {
                report.positions.push(p);
            } else { report.unavailable += 1; }
        }
        let options = menu(legal);
        let selected = action(row.next()?, &options, preview)?;
        let ns = row.next()?.parse().ok()?;
        report.ns = report.ns.checked_add(ns)?;
        #[cfg(not(porygon_leaf))]
        let votes = Votes::Teacher;
        #[cfg(porygon_leaf)]
        let votes = match self.purpose {
            Purpose::Series(actor) if actor==side => Votes::Filter(legal.request()==Request::Move),
            Purpose::Duel(follow) => Votes::Guarded(legal.request()==Request::Move,follow[side.index()],3.),
            Purpose::Contest {batches,retry,weights} => {
                let plan=if v.own.updated { retry } else { batches };
                Votes::Guarded(legal.request()==Request::Move,plan[side.index()],weights[side.index()])
            }
            Purpose::Continuation(_) => Votes::Guarded(legal.request()==Request::Move,super::series::FOLLOW,3.),
            #[cfg(porygon_leaf)]
            Purpose::Generation(_) | Purpose::Choices | Purpose::Roots(_) | Purpose::Depth(_) => Votes::Filter(legal.request()==Request::Move),
            _ => Votes::Teacher,
        };
        let visits = row.next()?;
        if row.next().is_some() { return None; }
        #[cfg(porygon_leaf)]
        if matches!(self.purpose,Purpose::Choices) {
            report.choices.observe(legal,v.own.updated,selected,visits)?;
        }
        #[cfg(porygon_leaf)]
        if matches!(self.purpose,Purpose::Roots(_) | Purpose::Depth(_)) {
            report.roots.record(v.me,v.own.updated,legal.request(),selected)?;
        }
        if options.len() == 1 {
            report.forced += 1;
            return (visits == "-").then_some(selected);
        }
        if let Some(partial) = visits.strip_prefix('-') {
            if !partial.is_empty() { distribution(partial, options.len(), report,votes)?; }
            report.fallback += 1;
            return Some(selected);
        }
        let target = distribution(visits, options.len(), report,votes)?;
        let chosen = options.iter().position(|&a| a == selected)?;
        if target.iter().any(|&p| p > target[chosen]) { return None; }
        #[cfg(porygon_leaf)]
        if legal.request()==Request::Move && !v.own.updated {
            match self.purpose {
                Purpose::Roots(super::branches::Target::Close) => report.roots.consider(self.seed,v,legal,chosen,&target,visits)?,
                Purpose::Roots(super::branches::Target::Tera) => report.roots.tera(v,legal,chosen,&target,visits)?,
                Purpose::Depth(model) => report.roots.early(v.me,legal,chosen,visits,model)?,
                _ => {}
            }
        }
        if preview {
            report.previews += 1;
            return Some(selected);
        }
        let Some(example) = Example::new(v, legal, selected) else {
            report.unsupported += 1;
            return Some(selected);
        };
        report.eligible += 1;
        match self.purpose {
            Purpose::Check | Purpose::Value(_) => {}
            #[cfg(porygon_leaf)]
            Purpose::Recover | Purpose::Series(_) | Purpose::Duel(_) | Purpose::Contest {..} | Purpose::Generation(_) |
            Purpose::Choices | Purpose::Roots(_) | Purpose::Depth(_) | Purpose::Continuation(_) => {}
            Purpose::Learn { soft } => {
                report.examples.push(if soft { example.with_distribution(target).ok()? } else { example });
            }
            Purpose::Compare(agents) => {
                for (i, agent) in agents.iter().enumerate() {
                    let predicted = agent.decide(v, legal, &mut rng.clone())?;
                    let j = options.iter().position(|&a| a == predicted)?;
                    report.agreement[i] += usize::from(j == chosen);
                    report.mass[i] += target[j];
                }
            }
        }
        Some(selected)
    }
}

struct Reader<'a>(Mutex<Replay<'a>>);

impl Agent for Reader<'_> {
    fn name(&self) -> &str { "visits-tape" }
    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        interrupt::checkpoint();
        let mut replay = self.0.lock().ok()?;
        #[cfg(porygon_leaf)]
        if let Purpose::Continuation(prefix) = replay.purpose {
            let i = v.me.index();
            let n = replay.report.scripted[i];
            if let Some(&action) = prefix[i].get(n) {
                replay.report.scripted[i] += 1;
                return Some(action);
            }
        }
        #[cfg(porygon_leaf)]
        if matches!(replay.purpose,Purpose::Series(_) | Purpose::Duel(_) | Purpose::Contest {..} | Purpose::Generation(_) |
                    Purpose::Choices | Purpose::Roots(_) | Purpose::Depth(_) | Purpose::Continuation(_)) {
            let r = &replay.report;
            let before = (r.ns,r.samples,r.iterations,r.forced,r.fallback,r.partial);
            let action = replay.next(v,legal,rng)?;
            let adjudicate = matches!(replay.purpose,Purpose::Contest {..});
            let r = &mut replay.report;
            let ns = r.ns-before.0;
            if adjudicate {
                charge(&mut r.charges,v.me,v.own.updated,ns)?;
            } else if ns>250_000_000 { return None; }
            let meter = &mut r.meters[v.me.index()];
            meter.ns += ns;
            meter.peak = meter.peak.max(ns);
            meter.calls += 1;
            meter.samples += r.samples-before.1;
            meter.iterations += r.iterations-before.2;
            meter.forced += r.forced-before.3;
            meter.fallback += r.fallback-before.4;
            meter.partial += r.partial-before.5;
            return Some(action);
        }
        replay.next(v,legal,rng)
    }
}

pub(super) fn replay(manifest: &Manifest, teams: [Team; 2], seed: u64, line: &str, purpose: Purpose<'_>) -> Result<Report> {
    let (digest, trace) = line.split_once('\t').ok_or("missing trace")?;
    let mut rows = trace.split('\t');
    if rows.next() != Some(&seed.to_string()) { return Err(format!("expected seed {seed}").into()); }
    let winner = rows.next().ok_or("missing outcome")?;
    let turns = rows.next().ok_or("missing turns")?.parse::<u16>()?;
    let decisions = rows.next().ok_or("missing decisions")?.parse::<usize>()?;
    let reader = Reader(Mutex::new(Replay { seed, rows, report: Report::default(), purpose }));
    let result = Runner::new([&reader; 2]).run(teams, seed, None);
    let mut replay = reader.0.into_inner().map_err(|_| "lost replay")?;
    let game = result.map_err(|e| format!("{seed} decision {}: {e}", replay.report.calls))?;
    replay.report.outcome = Some(game.outcome);
    #[cfg(porygon_leaf)]
    if matches!(purpose,Purpose::Recover | Purpose::Generation(None) | Purpose::Roots(_) | Purpose::Depth(_)) {
        replay.report.tape = Some(porygon::Shard::new(manifest,seed,false,game.outcome,game.turns,game.decisions.clone()));
    }
    #[cfg(porygon_leaf)]
    if let Purpose::Continuation(prefix) = purpose
        && replay.report.scripted != prefix.each_ref().map(Vec::len) {
        return Err("incomplete intervention prefix".into());
    }
    if game.outcome.as_str() != winner || game.turns != turns || game.decisions.len() != decisions
        || replay.rows.next().is_some() {
        return Err(format!("self-play trace drift at {seed}").into());
    }
    #[cfg(porygon_leaf)]
    if matches!(purpose,Purpose::Contest {..}) {
        let report=&mut replay.report;
        if report.charges.len()!=game.decisions.len() { return Err("clock count drift".into()); }
        for ((side,ns),decision) in report.charges.drain(..).zip(&game.decisions) {
            if side!=decision.side { return Err("clock side drift".into()); }
            report.timing.record(decision.request,side,ns)?;
        }
        for (timing,meter) in report.timing.costs.iter().zip(&report.meters) {
            if timing.cpu_ns!=u128::from(meter.ns) { return Err("clock total drift".into()); }
        }
        report.timing.adjudicate(game.outcome)?;
    }
    if checksum(manifest,seed,game,trace)!=digest {
        return Err(format!("self-play trace drift at {seed}").into());
    }
    Ok(replay.report)
}

pub(super) fn roster(team: &Team) -> Vec<SpeciesId> {
    let mut ids = team.sets.iter().map(|s| s.species).collect::<Vec<_>>();
    ids.sort_unstable();
    ids
}

pub(super) fn distinct(source: &Teams) -> Result<HashSet<Vec<SpeciesId>>> {
    let mut seen = HashSet::new();
    for seed in 72000..76096 { seen.insert(roster(&source.generate(seed)?)); }
    for seed in super::SMOKE.chain(TRAIN).chain(TEST) {
        for team in continuations::matchup(source, seed)? {
            if !seen.insert(roster(&team)) { return Err(format!("repeated roster at {seed}").into()); }
        }
    }
    eprintln!("distinct rosters including prior and smoke {}", seen.len());
    Ok(seen)
}

pub(super) fn read(source: &Teams, manifest: &Manifest, path: &Path, seeds: Range<u64>, purpose: Purpose<'_>,
        mut visit: impl FnMut(u64, Report) -> Result<()>) -> Result<Fnv1a> {
    let mut input = BufReader::new(fs::File::open(path)?).lines();
    let mut digest = Fnv1a::new();
    digest.write(include_bytes!("fit.rs"));
    for seed in seeds {
        interrupt::checkpoint();
        let line = input.next().ok_or("missing game")??;
        let report = replay(manifest, continuations::matchup(source, seed)?, seed, &line, purpose)?;
        visit(seed, report)?;
        digest.write(line.as_bytes());
        digest.write(b"\n");
    }
    if input.next().is_some() { return Err("extra games in corpus".into()); }
    Ok(digest)
}

fn costs(dir: &Path, label: &str) -> Result<fs::File> {
    let mut out = fs::File::create_new(dir.join(format!("{label}.tsv")))?;
    writeln!(out, "seed\tcalls\tdecision_ns\tsamples\titerations\tpartial\tforced\tfallback\tpreviews\tunsupported\teligible")?;
    Ok(out)
}

fn record(out: &mut fs::File, seed: u64, row: &Report) -> Result<()> {
    writeln!(out, "{seed}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", row.calls, row.ns,
        row.samples, row.iterations, row.partial, row.forced, row.fallback, row.previews, row.unsupported, row.eligible)?;
    Ok(())
}

fn fit(source: &Teams, manifest: &Manifest, path: &Path, dir: &Path, soft: bool) -> Result<(Student, [u8; 32])> {
    let label = if soft { "soft" } else { "hard" };
    let mut out = if soft { Some(costs(dir, "train")?) } else { None };
    let mut examples = Vec::new();
    let mut digest = read(source, manifest, path, TRAIN, Purpose::Learn { soft }, |seed, mut row| {
        if let Some(out) = &mut out { record(out, seed, &row)?; }
        examples.append(&mut row.examples);
        Ok(())
    })?;
    let raw = digest.digest();
    digest.write(label.as_bytes());
    eprintln!("{label} examples={} corpus={}", examples.len(), hex(&digest.digest()));
    let model = Student::fit(&mut examples, true, digest.digest())?;
    let student = Student::decode(&model)?;
    fs::write(dir.join(format!("{label}.txt")), model)?;
    Ok((student, raw))
}

fn compare(train: &Path, test: &Path, dir: &Path) -> Result<()> {
    let engine = Projection::new(TEACHER)?;
    let manifest = identity(&engine);
    let source = Teams::gen9ou_sets()?;
    distinct(&source)?;
    let (soft, first) = fit(&source, &manifest, train, dir, true)?;
    let (hard, second) = fit(&source, &manifest, train, dir, false)?;
    if first != second { return Err("training traces changed between fits".into()); }
    let student = Student::decode(include_str!("../../../../crates/porygon/tests/fixtures/student32.txt"))?;
    let agents: [&dyn Agent; 4] = [&soft, &hard, &student, &engine.fallback];
    let names = ["soft", "hard", "student32", "exchange48"];
    let mut totals = costs(dir, "test")?;
    let mut scores = fs::File::create_new(dir.join("scores.tsv"))?;
    writeln!(scores, "seed\tpolicy\teligible\tagree\tmass")?;
    let mut data = Vec::new();
    let mut eligible = 0;
    let mut hits = [0; 4];
    let digest = read(&source, &manifest, test, TEST, Purpose::Compare(agents), |seed, row| {
        record(&mut totals, seed, &row)?;
        let mass = row.mass.map(|x| x / row.eligible.max(1) as f64);
        for i in 0..4 {
            hits[i] += row.agreement[i];
            writeln!(scores, "{seed}\t{}\t{}\t{}\t{}", names[i], row.eligible, row.agreement[i], mass[i])?;
        }
        eligible += row.eligible;
        data.push(mass);
        Ok(())
    })?;
    let mut result = fs::File::create_new(dir.join("comparison.txt"))?;
    writeln!(result, "games={} eligible={eligible} test={}", data.len(), hex(&digest.digest()))?;
    let means = [0,1,2,3].map(|i| data.iter().map(|row| row[i]).sum::<f64>() / data.len() as f64);
    for i in 0..4 {
        writeln!(result, "{} {} mass={:.8} agree={}", names[i], agents[i].name(), means[i], hits[i])?;
    }
    let mut selected = None;
    for i in 0..2 {
        let mut passed = true;
        for j in 2..4 {
            let diffs = data.iter().map(|r| r[i]-r[j]).collect::<Vec<_>>();
            let (mean, se) = intervention::estimate(&diffs);
            let lower = intervention::lower_at(&diffs, 80.);
            writeln!(result, "{} vs {} gain={mean:.8} se={se:.8} lower={lower:.8}", names[i], names[j])?;
            passed &= lower > 0.;
        }
        if passed && selected.is_none_or(|k| means[i] > means[k]) { selected = Some(i); }
    }
    writeln!(result, "selected={}", selected.map_or("none", |i| names[i]))?;
    Ok(())
}

pub(super) fn run(train: &Path, test: &Path, dir: &Path) -> Result<()> {
    publish(dir, |staging| compare(train, test, staging))
}

pub(super) fn publish(dir: &Path, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    if dir.try_exists()? { return Err(format!("{dir:?} exists").into()); }
    let staging = dir.with_file_name(format!(".distill-{}.pending", std::process::id()));
    fs::create_dir(&staging)?;
    let result = write(&staging).and_then(|()| {
        interrupt::checkpoint();
        fs::rename(&staging, dir)?;
        Ok(())
    });
    if result.is_err() { fs::remove_dir_all(staging)?; }
    result
}

#[test]
fn samples_have_equal_weight_and_keep_unvisited_options() {
    let mut report = Report::default();
    let p = distribution("1000,0,0;0,4000,0;500,500,0", 3, &mut report,Votes::Teacher).unwrap();
    assert_eq!(p, [0.5, 0.5, 0.]);
    assert_eq!((report.samples, report.iterations, report.partial), (3,6000,1));
    for bad in ["", "0,0", "1000", "1000,0,0", "1,999;1000,0", "999,0", "x,y", "4294967295,1",
                "1000,0;4000,0;1000,0;4000,0;3000,0;1000,0"] {
        assert!(distribution(bad, 2, &mut Report::default(),Votes::Teacher).is_none(), "{bad}");
    }
}

#[test]
fn preview_order_must_be_a_complete_permutation() {
    assert_eq!(action("team 324561", &[], true), Some(Choice::team(&[2,1,3,4,5,0])));
    for bad in ["team 1234567","team 123455","team 023456","team 12345","team 12345t"] {
        assert_eq!(action(bad, &[], true), None);
    }
}

#[test]
fn split_rosters_are_disjoint_from_the_teacher_prior() {
    distinct(&Teams::gen9ou_sets().unwrap()).unwrap();
}

#[test]
fn replay_requires_matching_roles_menus_counts_and_digest() {
    let seed = super::SMOKE.start;
    let source = Teams::gen9ou_sets().unwrap();
    let teams = continuations::matchup(&source, seed).unwrap();
    let engine = Projection::new(TEACHER).unwrap();
    let manifest = identity(&engine);
    let buffer = Mutex::new(String::new());
    let teacher = super::Teacher { engine: &engine, trace: &buffer };
    let game = Runner::new([&teacher; 2]).run(teams.clone(), seed, None).unwrap();
    let trace = buffer.into_inner().unwrap();
    let row = format!("{seed}\t{}\t{}\t{}{trace}", game.outcome.as_str(), game.turns, game.decisions.len());
    let line = format!("{}\t{row}", checksum(&manifest, seed, game, &row));
    let check = |text: &str| replay(&manifest, teams.clone(), seed, text, Purpose::Learn { soft: true });
    let result = check(&line).unwrap();
    let value = |text: &str| replay(&manifest, teams.clone(), seed, text, Purpose::Value(&engine));
    let scored = value(&line).unwrap();
    assert!(!scored.positions.is_empty());
    assert_eq!(scored.outcome, result.outcome);
    assert!(scored.positions.len() + scored.unavailable <= result.calls - result.previews);
    assert_eq!(result.previews, 2);
    assert_eq!(result.examples.len(), result.eligible);
    assert!(result.eligible > 0);
    assert_eq!(result.calls, result.eligible + result.previews + result.forced + result.fallback + result.unsupported);
    for changed in [line.replacen("P1|", "P2|", 1), line.replacen("team ", "team 0", 1),
                    line.replacen(',', ",1,", 1), format!("bad\t{row}"), format!("{line}\textra")] {
        assert!(check(&changed).is_err());
        assert!(value(&changed).is_err());
    }
}

#[test]
#[cfg(porygon_leaf)]
fn verify_weighted_reply_batches_and_preview_separately() {
    let votes = |text: &str,rule| distribution(text,2,&mut Report::default(),rule);
    let initial = "1000,0;1000,0;1000,0;1000,0;1000,0";
    let moves = format!("{initial};0,3000;0,2000;0,4000;0,2000;0,2000");
    assert_eq!(votes(&moves,Votes::Filter(true)).unwrap(),[0.25,0.75]);
    assert!(votes(&moves,Votes::Teacher).is_none());
    assert!(votes(&moves,Votes::Filter(false)).is_none());
    assert!(votes(&format!("{moves};0,1000"),Votes::Filter(true)).is_none());
    assert!(votes(&format!("{initial};0,2000;0,1000"),Votes::Filter(true)).is_none());
    assert!(votes(&format!("{initial};0,3000;0,2000;0,4000;0,2000;0,1000"),Votes::Filter(true)).is_none());
    let preview = "1000,0;0,4000;0,1000;0,3000;0,3000";
    assert!(votes(preview,Votes::Filter(false)).is_some());
    assert!(votes(preview,Votes::Teacher).is_none());
    assert!(votes(preview,Votes::Filter(true)).is_none());
}

#[cfg(porygon_leaf)]
#[test]
fn accept_guarded_prefixes_only_at_the_final_sample_boundary() {
    let vote = |text: &str,plan| {
        let mut report = Report::default();
        distribution(text,2,&mut report,plan).map(|_| (report.samples,report.partial,report.iterations))
    };
    let guarded = Votes::Guarded(true,6,3.);
    assert_eq!(vote("7,93",guarded),Some((1,1,100)));
    for bad in ["0,0","10,91","0,1100","400,100;0,1000","250,749"] {
        assert!(vote(bad,guarded).is_none());
    }
    let prefix = "1000,0;0,1000;0,1000;0,1000;0,1000;0,3000";
    assert_eq!(vote(&format!("{prefix};0,1000"),guarded),Some((7,1,9000)));
    assert!(vote(&format!("{prefix};0,1000;0,1000"),guarded).is_none());
    let full = format!("{prefix};0,2000;0,2000;0,2000;0,2000");
    assert_eq!(vote(&full,guarded),Some((10,0,16000)));
    assert!(vote(&full,Votes::Guarded(true,5,3.)).is_none());
    assert!(vote("0,100",Votes::Filter(true)).is_none());
    assert!(vote("0,100",Votes::Teacher).is_none());
    assert!(vote("0,100",Votes::Guarded(false,6,3.)).is_some());
}

#[cfg(all(test,porygon_leaf))]
#[test]
fn a_refusal_is_part_of_the_same_deadline_and_cannot_change_seats() {
    let mut trace=Vec::new();
    assert!(charge(&mut trace,SideId::P1,true,1).is_none());
    charge(&mut trace,SideId::P1,false,170_000_000).unwrap();
    assert!(charge(&mut trace,SideId::P2,true,1).is_none());
    charge(&mut trace,SideId::P1,true,90_000_000).unwrap();
    charge(&mut trace,SideId::P1,false,0).unwrap();
    assert_eq!(trace,[(SideId::P1,260_000_000),(SideId::P1,0)]);
    charge(&mut trace,SideId::P1,true,u64::MAX).unwrap();
    assert!(charge(&mut trace,SideId::P1,true,1).is_none());
}

#[cfg(all(test,porygon_leaf))]
#[test]
fn replay_applies_the_competitors_vote_weight_only_to_followups() {
    let five="1000,0;1000,0;1000,0;1000,0;1000,0";
    let votes=|weight,text:&str| distribution(text,2,&mut Report::default(),Votes::Guarded(true,6,weight)).unwrap();
    assert_eq!(votes(6.,five),vec![1.,0.]);
    let six=format!("{five};0,3000");
    assert_eq!(votes(6.,&six),vec![5./11.,6./11.]);
    assert_eq!(votes(1.5,&six),vec![5./6.5,1.5/6.5]);
}
