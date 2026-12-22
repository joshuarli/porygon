use super::{SearchSchedule, openings, replication, search_rosters};
use pikapro::data::SpeciesId;
use pikapro_protocol::details_species;
use porygon::{Teams,contract::Fnv1a,shard::hex};
use std::{collections::HashSet, fs::File, io::Write, path::Path};

type Result<T> = std::result::Result<T,String>;
type Rosters = HashSet<Vec<SpeciesId>>;
const POOLS: [&str;3] = ["sets","uniform","hybrid"];
const PEERS: [&str;2] = ["simple","duel"];

fn shown(mut ids: Vec<SpeciesId>) -> Vec<SpeciesId> {
    for id in &mut ids { *id = details_species(*id); }
    ids.sort_unstable();
    ids
}

struct Reservation {
    sets: Teams,
    uniform: Teams,
    seen: Rosters,
}

impl Reservation {
    fn new() -> Result<Self> {
        let sets = Teams::gen9ou_sets()?;
        let uniform = Teams::gen9ou_uniform()?;
        let mut seen = search_rosters(SearchSchedule::Support)?;
        for (first,n) in [(694681600,4),(697958400,256),(701235200,256),(704512000,256),
                          (707788800,256),(711065600,1024),(714342400,1024),(717619200,1024),(720896000,1024)] {
            for seed in first..first+n {
                for t in super::pair(&sets,seed)? { seen.insert(shown(super::roster(&t))); }
            }
        }
        for roster in replication::exclusions(&sets,&uniform)? { seen.insert(shown(roster)); }
        Ok(Self { sets,uniform,seen })
    }

    fn reserve(&mut self, first: u64, pool: &str, count: usize, exact: bool) -> Result<Vec<u64>> {
        let mut seeds = Vec::with_capacity(count);
        for s in first..first+16384 {
            let Some(draw) = openings::generate(&self.sets,&self.uniform,s,pool)? else { continue };
            let [a,b] = draw.teams.each_ref().map(|t| shown(super::roster(t)));
            if a==b || self.seen.contains(&a) || self.seen.contains(&b) {
                if exact { return Err(format!("collision at {s}")); }
                eprintln!("repeated {pool} roster at {s}");
                continue;
            }
            self.seen.insert(a);
            self.seen.insert(b);
            seeds.push(s);
            if seeds.len()==count { return Ok(seeds); }
        }
        Err(format!("not enough new {pool} draws at {first}"))
    }

    fn panel(&mut self, id: &str, start: u64, smoke: bool, out: &mut String) -> Result<()> {
        for (i,pool) in POOLS.into_iter().enumerate() {
            for (j,peer) in PEERS.into_iter().enumerate() {
                let base = start+32768*4*(i*2+j) as u64;
                let (groups,n,size) = if smoke { (1,4,4) }
                    else if pool=="sets" { (1,2048,32) } else { (4,8192,512) };
                let mut block = 0;
                for group in 0..groups {
                    let seeds = self.reserve(base+32768*group,pool,n,false)?;
                    for slice in seeds.chunks_exact(size) {
                        let row = slice.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
                        out.push_str(&format!("{id}\t{pool}\t{peer}\t{block}\t{row}\n"));
                        block += 1;
                    }
                }
                if block!=if smoke { 1 } else { 64 } { return Err("incomplete panel".into()); }
            }
        }
        Ok(())
    }
}

pub(super) fn plan(output: &Path) -> Result<()> {
    let mut schedule = Reservation::new()?;
    let prior = schedule.seen.len();
    let mut text = "panel\tpool\tpeer\tblock\tseeds\n".to_owned();
    schedule.panel("smoke",766771200,true,&mut text)?;
    for (first,n) in [(770048000,256),(773324800,256),(776601600,1024),(779878400,1024)] {
        let draws = schedule.reserve(first,"sets",n,true)?;
        if !draws.into_iter().eq(first..first+n as u64) { return Err("external seed drift".into()); }
    }
    schedule.panel("a",783155200,false,&mut text)?;
    schedule.panel("b",786432000,false,&mut text)?;
    let distinct = schedule.seen.len();
    if distinct!=prior+2*(24+2560+270336) { return Err("invalid reserved count".into()); }
    let mut hash = Fnv1a::new();
    hash.write(text.as_bytes());
    eprintln!("prior={prior} distinct={distinct} schedule={}",hex(&hash.digest()));
    File::create_new(output).and_then(|mut file| file.write_all(text.as_bytes())).map_err(|e| e.to_string())
}

#[test]
fn reserve_against_displayed_species_and_both_seats() {
    let mut r = Reservation {
        sets:Teams::gen9ou_sets().unwrap(), uniform:Teams::gen9ou_uniform().unwrap(), seen:HashSet::new(),
    };
    let seed = 766771200;
    let pair = super::pair(&r.sets,seed).unwrap();
    r.seen.insert(shown(super::roster(&pair[1])));
    assert!(r.reserve(seed,"sets",1,true).is_err());
    assert_eq!(r.seen.len(),1);
    assert_eq!(r.reserve(seed,"sets",1,false).unwrap(),[seed+1]);
    assert_eq!(r.seen.len(),3);
    let dex = pikapro::Format::gen9_ou().dex;
    assert_eq!(shown(vec![dex.species_by_name("Greninja-Bond").unwrap()]),
        vec![dex.species_by_name("Greninja").unwrap()]);
}

const AGENT: &str = "projection-PacedVisits(10)-9ee034726f5a511c3d116e0aa63e2ecc651fccc302e4235394f4f1bb7679e2fa-reserve-f7a2a0963fe41286c882a8ffe743aba9fbffc6de58b110d5d79680aed3c230bc";
const DRIVER: &str = "8f89dfefaa170f0e495388d78f8c0829eefba74899a1c6728d089499cdcafc73";

fn score_bound(hist: &[usize;5]) -> f64 {
    (1.+super::lower_at(hist,760.))/2.
}

#[derive(Clone, Copy)]
pub(super) enum Phase { Calibration, Confirmation, Trial }

pub(super) fn external(root: &Path,phase: Phase) -> Result<()> {
    let windows: &[(&str,u64,usize)] = match phase {
        Phase::Calibration => &[("x",770048000,8)],
        Phase::Confirmation => &[("y",773324800,8)],
        Phase::Trial => &[("a",776601600,32),("b",779878400,32)],
    };
    let mut matched = true;
    let mut cleared = true;
    for &(window,first,blocks) in windows {
        let mut cost = super::Cost::default();
        let mut hist = [0;5];
        for b in 0..blocks {
            let dir = root.join(format!("{window}{b:02}-reserve"));
            let values = super::read_measured(&dir,first+32*b as u64,32,AGENT,
                super::FORECAST.opponent.1,DRIVER,Some(&mut cost))?;
            for score in values { hist[(4.*score) as usize] += 1; }
        }
        let n = hist.iter().sum::<usize>();
        if n!=blocks*32 { return Err("missing challenger pair".into()); }
        let points = hist.iter().enumerate().map(|(k,n)| (k*n) as f64/2.).sum::<f64>();
        let score = points/(2*n) as f64;
        let lower = score_bound(&hist);
        matched &= cost.matched();
        cleared &= lower>0.35;
        println!("first={first} pairs={n} points={points} score={score:.8} lower={lower:.8} hist={hist:?} native_ns={} rival_us={} matched={}",
            cost.native_ns,cost.rival_us,cost.matched());
    }
    if !matched || (matches!(phase,Phase::Trial) && !cleared) { return Err("challenger gate failed".into()); }
    Ok(())
}

#[test]
fn score_bounds_use_pairs_and_map_the_two_extremes() {
    assert!(score_bound(&[1024,0,0,0,0]).abs()<1e-12);
    assert!(score_bound(&[0,0,0,0,1024])>0.98);
    assert!(score_bound(&[650,0,0,0,350])<0.35);
    let split = score_bound(&[0,0,1024,0,0]);
    assert!(split>0.35 && split<0.5);
    assert!(split>score_bound(&[512,0,0,0,512]));
}
