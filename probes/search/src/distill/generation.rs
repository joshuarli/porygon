use super::{Agent, Fnv1a, Manifest, Projection, Result, Teams, continuations, fit, hex, interrupt,
    record, replies, series::{FOLLOW, Meter, SIZE, schedule::SERIES}};
use porygon::Outcome;
use std::{fmt::Write, io::Write as _, ops::Range, path::Path};

pub(super) fn seeds(name: &str) -> Result<Range<u64>> {
    let (_,first,n) = SERIES[5..].iter().find(|entry| entry.0==name).ok_or("expected train or test")?;
    Ok(*first..*first+*n as u64)
}

pub(super) fn block(name: &str, k: usize) -> Result<Range<u64>> {
    let split = seeds(name)?;
    let offset = k.checked_mul(SIZE).ok_or("invalid self-play block")?;
    if offset>=(split.end-split.start) as usize { return Err("self-play block outside split".into()); }
    let start = split.start+offset as u64;
    Ok(start..(start+SIZE as u64).min(split.end))
}

pub(super) fn corpus() -> Result<Manifest> {
    let policy = "reply-selfplay-1-4d19e8a1d48f6cd8ada7b9387884babfbcc5daf4af3a3a9f9e01831ba56cad30";
    let id = porygon::shard::parse_hex32("0efc1a695bc9bfcdf9f34962ba08e0801fc5552358a9da0efa9c9de6433add97")?;
    Ok(Manifest::gen9ou("pikapro-teams:sets",policy).for_replay(id)?)
}

pub(super) fn parent() -> Result<Projection> {
    Ok(replies::live::engine(&format!("fitted-replies:{FOLLOW}"))?)
}

fn identity(engine: &Projection) -> Manifest {
    let mut id = Fnv1a::new();
    for source in [include_bytes!("../distill.rs").as_slice(),include_bytes!("generation.rs"),
                   include_bytes!("series.rs"),include_bytes!("fit.rs"),engine.name().as_bytes()] {
        id.write(source);
    }
    let name = format!("reply-selfplay-1-{}",hex(&id.digest()));
    Manifest::gen9ou("pikapro-teams:sets",name)
}

fn play(source: &Teams, engine: &Projection, manifest: &Manifest, seed: u64) -> Result<String> {
    let teams = continuations::matchup(source,seed)?;
    let line = record(manifest,[engine;2],teams.clone(),seed)?;
    let report = fit::replay(manifest,teams,seed,&line,fit::Purpose::Generation(None))?;
    if report.meters.iter().any(|m| m.ns==0) { return Err("missing self-play CPU".into()); }
    Ok(line)
}

fn collect(name: &str, k: usize) -> Result<()> {
    let range = block(name,k)?;
    let source = Teams::gen9ou_sets()?;
    let engine = parent()?;
    let manifest = identity(&engine);
    let mut output = String::new();
    for seed in range { writeln!(output,"{}",play(&source,&engine,&manifest,seed)?)?; }
    interrupt::checkpoint();
    std::io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}

fn verify(name: &str, file: &Path) -> Result<()> {
    let split = seeds(name)?;
    let source = Teams::gen9ou_sets()?;
    let engine = parent()?;
    let manifest = identity(&engine);
    let mut costs = [Meter::default(),Meter::default()];
    let mut outcomes = [0usize;3];
    let id = fit::read(&source,&manifest,file,split,fit::Purpose::Generation(None),|_,report| {
        for (total,game) in costs.iter_mut().zip(&report.meters) {
            if game.ns==0 { return Err("missing self-play CPU".into()); }
            total.add(game);
        }
        let i = match report.outcome.ok_or("missing outcome")? {
            Outcome::P1 => 0,
            Outcome::P2 => 1,
            Outcome::Draw => 2,
            _ => return Err("unfinished self-play".into()),
        };
        outcomes[i]+=1;
        Ok(())
    })?;
    println!("{} manifest={} parent={}",manifest.policy,hex(&manifest.hash()),engine.name());
    println!("{name} digest={} p1_p2_draw={outcomes:?}",hex(&id.digest()));
    println!("p1 {:?}\np2 {:?}",costs[0],costs[1]);
    Ok(())
}

pub(super) fn contrasts(out: &mut impl std::io::Write, games: &[[f64;3]], scale: f64) -> Result<()> {
    use crate::intervention::{estimate,lower_at};
    let labels = ["frozen","refit","expanded"];
    if !matches!(scale,1.|2.) || games.len()<2 || games.iter().flatten().any(|x| !(0.0..=scale).contains(x)) {
        return Err("invalid held-out losses".into());
    }
    writeln!(out,"paired_games={} unsupported_contributes_zero=true",games.len())?;
    for (i,label) in labels.iter().enumerate() {
        let loss = games.iter().map(|g| g[i]).sum::<f64>()/games.len() as f64;
        writeln!(out,"{label} paired_loss={loss:.9}")?;
    }
    for (i,j) in [(0,1),(0,2),(1,2)] {
        let differences = games.iter().map(|g| (g[i]-g[j])/scale).collect::<Vec<_>>();
        let (gain,se) = estimate(&differences);
        let lower = scale*lower_at(&differences,120.);
        writeln!(out,"{} vs {} gain={:.9} se={:.9} lower={lower:.9} passed={}",
            labels[j],labels[i],gain*scale,se*scale,lower>0.)?;
    }
    Ok(())
}

pub(super) fn run(args: &[String]) -> Result<()> {
    match args {
        [cmd,name,k] if cmd=="play" => collect(name,k.parse()?),
        [cmd,name,file] if cmd=="verify" => verify(name,Path::new(file)),
        [cmd,name,file] if cmd=="pressure" => replies::pressure::run(name,Path::new(file)),
        [cmd,train,test,dir] if cmd=="switches" =>
            fit::publish(Path::new(dir), |staged| replies::switches::run(Path::new(train),Path::new(test),staged)),
        [cmd,train,test,dir] if cmd=="value" =>
            fit::publish(Path::new(dir), |staged| super::value::refit(Path::new(train),Path::new(test),staged)),
        [cmd,train,test,dir] if cmd=="capacity" =>
            fit::publish(Path::new(dir), |staged| replies::capacity::run(Path::new(train),Path::new(test),staged)),
        [cmd,train,test,dir] if cmd=="choices" =>
            fit::publish(Path::new(dir), |staged| super::choices::run(Path::new(train),Path::new(test),staged)),
        [cmd,train,test,dir] if cmd=="replies" =>
            fit::publish(Path::new(dir), |staged| replies::refit(Path::new(train),Path::new(test),staged)),
        _ => Err(super::HELP.into()),
    }
}

#[test]
fn the_filter_never_trains_on_direct_or_held_out_games() {
    for name in ["smoke","calibration","confirmation","a","b"] {
        assert!(block(name,0).is_err());
    }
    assert_eq!(block("train",127).unwrap(),825757664..825757696);
    assert_eq!(block("test",0).unwrap(),829030400..829030432);
    assert!(block("train",128).is_err());
    assert!(block("test",32).is_err());
    assert!(block("train",usize::MAX).is_err());
}

#[test]
fn both_players_must_follow_the_fitted_schedule() {
    if !crate::tests::isolated_process() { return; }
    let seed = 809369600;
    let source = Teams::gen9ou_sets().unwrap();
    let engine = parent().unwrap();
    let manifest = identity(&engine);
    let line = play(&source,&engine,&manifest,seed).unwrap();
    let teams = continuations::matchup(&source,seed).unwrap();
    let check = |purpose| fit::replay(&manifest,teams.clone(),seed,&line,purpose);
    for me in super::SideId::BOTH { assert!(check(fit::Purpose::Series(me)).is_err()); }
    let report = check(fit::Purpose::Generation(None)).unwrap();
    let projected = check(fit::Purpose::Generation(Some(&engine))).unwrap();
    assert!(!projected.positions.is_empty());
    assert_eq!(report.outcome,projected.outcome);
    assert!(fit::replay(&corpus().unwrap(),teams,seed,&line,fit::Purpose::Generation(None)).is_err());
    assert!(report.tape.is_some());
    assert!(report.meters.iter().all(|m| m.samples>0 && m.iterations>=1000 && m.peak<=250_000_000));
}

#[test]
fn compare_the_three_models_by_paired_game_loss_in_original_units() {
    let mut log = Vec::new();
    let games = [[1.5,1.,0.5];128];
    assert!(contrasts(&mut log,&games,1.).is_err());
    assert!(contrasts(&mut log,&[[f64::NAN;3];2],2.).is_err());
    assert!(contrasts(&mut log,&games[..1],2.).is_err());
    assert!(log.is_empty());
    contrasts(&mut log,&games,2.).unwrap();
    let text = String::from_utf8(log).unwrap();
    assert!(text.contains("refit vs frozen gain=0.500000000"));
    assert!(text.contains("expanded vs frozen gain=1.000000000"));
    assert!(text.contains("expanded vs refit gain=0.500000000"));
    assert_eq!(text.matches("passed=true").count(),3);
    let mut no_change = Vec::new();
    contrasts(&mut no_change,&[[0.;3];64],1.).unwrap();
    assert_eq!(String::from_utf8(no_change).unwrap().matches("passed=false").count(),3);
}
