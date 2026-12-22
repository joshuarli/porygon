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
