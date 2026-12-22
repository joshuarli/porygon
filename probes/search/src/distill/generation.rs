use super::{Agent, Fnv1a, Manifest, Projection, Result, Teams, continuations, fit, hex, interrupt,
    record, replies, series::{FOLLOW, Meter, SIZE, schedule::SERIES}};
use porygon::Outcome;
use std::{fmt::Write, io::Write as _, ops::Range, path::Path};

pub(super) fn seeds(name: &str) -> Result<Range<u64>> {
    let (_,first,n) = SERIES[5..].iter().find(|entry| entry.0==name).ok_or("expected train or test")?;
    Ok(*first..*first+*n as u64)
}

fn block(name: &str, k: usize) -> Result<Range<u64>> {
    let split = seeds(name)?;
    let offset = k.checked_mul(SIZE).ok_or("invalid self-play block")?;
    if offset>=(split.end-split.start) as usize { return Err("self-play block outside split".into()); }
    let start = split.start+offset as u64;
    Ok(start..(start+SIZE as u64).min(split.end))
}

fn parent() -> Result<Projection> {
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
    let report = fit::replay(manifest,teams,seed,&line,fit::Purpose::Generation)?;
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
    let id = fit::read(&source,&manifest,file,split,fit::Purpose::Generation,|_,report| {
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

pub(super) fn run(args: &[String]) -> Result<()> {
    match args {
        [cmd,name,k] if cmd=="play" => collect(name,k.parse()?),
        [cmd,name,file] if cmd=="verify" => verify(name,Path::new(file)),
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
    let report = check(fit::Purpose::Generation).unwrap();
    assert!(report.tape.is_some());
    assert!(report.meters.iter().all(|m| m.samples>0 && m.iterations>=1000 && m.peak<=250_000_000));
}
