//! Experimental roster and lead decisions from the replayed heuristic opening catalog.
#[path = "arena/interval.rs"]
mod interval;
#[path = "arena/simple.rs"]
mod simple;
#[path = "roster/matrix.rs"]
mod matrix;
#[path = "arena/lead.rs"]
mod lead;
#[path = "roster/trainer.rs"]
mod trainer;

use pikapro::{BattleRng, Format, Seed, Team, data::{SpeciesId, Stat, to_id}};
use pikapro_protocol::details_species;
use porygon::{Teams, contract::{Fnv1a, Stream, stream_seed}, shard::hex, teams::OPPONENT_MASK};
use std::{collections::{BTreeMap, HashSet}, ops::Range};

const WEIGHTS: &str = include_str!("../../../probes/search/evidence/experience/weights.tsv");
const FINGERPRINT: &str = "3aeb818d6d1689878e16dd5870bf6ceb1ddc94d901645d933a7c3347b17cb720";
const TRAIN: Range<u64> = 589824000..590824000;
const RETIRED: [u64;3] = [619315200,622592000,625868800];
const FIRST: [u64;3] = [632422400,635699200,638976000];
const OPTIONS: usize = 8;
const PAIRS: usize = 8192;
const HELP: &str = "roster check
  Validate the frozen million-game estimates and check all evaluation rosters for overlap.
roster trial
  Check rosters, score eight teams and all six leads on the first team in both seats.
  Emit one TSV row per draw and paired comparisons to stderr. A failed gate exits nonzero.
  Example: cargo run --release --offline --locked -p porygon --example roster -- trial > scores.tsv
roster leads SLATES.tsv
  Fit the two opening policies from the frozen six-lead interventions.
  Play every available opening in both seats and write scores to stdout.
  Example: roster leads scores.tsv > openings.tsv";
type Result<T> = std::result::Result<T,String>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Rating {
    member: f64,
    lead: f64,
}

#[derive(Default, Clone, Copy)]
struct Counts {
    n: u64,
    points: u64,
}

impl Counts {
    fn value(self, center: f64) -> f64 {
        (self.points as f64 - self.n as f64 + 256.*center)/(self.n as f64 + 256.)
    }
}

fn rating(member: Counts, lead: Counts) -> Rating {
    let member = member.value(0.);
    Rating { member, lead: lead.value(member) }
}

struct Bank(BTreeMap<SpeciesId, [Rating;2]>);

impl Bank {
    fn load(text: &str) -> Result<Self> {
        let mut id = Fnv1a::new();
        id.write(text.as_bytes());
        if hex(&id.digest())!=FINGERPRINT { return Err("wrong opening catalog".into()); }
        let mut rows = text.lines();
        let header = rows.next().ok_or("empty catalog")?.split('\t').collect::<Vec<_>>();
        if header.len()!=10 || header[0]!="experimental-openings-1" ||
            header[7]!=TRAIN.start.to_string() || header[8]!=(TRAIN.end-TRAIN.start).to_string() ||
            rows.next()!=Some("role\tspecies\tsamples\thalf_points\tgroups\tse") {
            return Err("unexpected weights schema or training window".into());
        }
        let dex = Format::gen9_ou().dex;
        let mut data = BTreeMap::new();
        let mut totals = [[0u64;2];2];
        for line in rows {
            let cells = line.split('\t').collect::<Vec<_>>();
            let [role,name,n,points,_,_] = cells.as_slice() else { return Err("invalid weights".into()) };
            let i = match *role { "member" => 0, "lead" => 1, _ => return Err("unknown role".into()) };
            let species = dex.species_by_name(name).ok_or_else(|| format!("unknown species {name}"))?;
            let entry = &mut data.entry(species).or_insert([Counts::default();2])[i];
            let n = n.parse::<u64>().map_err(|e| e.to_string())?;
            let points = points.parse::<u64>().map_err(|e| e.to_string())?;
            if entry.n!=0 || n==0 || points>2*n || to_id(dex.species(species).name)!=*name {
                return Err(format!("invalid weight for {name}"));
            }
            *entry = Counts { n, points };
            totals[i][0] += n;
            totals[i][1] += points;
        }
        if data.len()!=450 || totals!=[[12000000;2],[2000000;2]] || data.values().any(|x| x[0].n<x[1].n) {
            return Err("incomplete roster estimates".into());
        }
        let scores: Vec<_> = data.values().map(|&[member,lead]| rating(member,lead)).collect();
        let mut placebo = scores.clone();
        BattleRng::new(Seed::fast(0x72416e6b53687566)).shuffle(&mut placebo);
        Ok(Self(data.into_keys().zip(placebo.into_iter().zip(scores).map(|(a,b)| [a,b])).collect()))
    }

    fn values(&self, species: SpeciesId) -> Result<[Rating;2]> {
        self.0.get(&details_species(species)).copied().ok_or_else(|| format!("no rating for {species:?}"))
    }

    fn select(&self, candidates: &[Team]) -> Result<([usize;3],[usize;2])> {
        if candidates.len()!=OPTIONS { return Err("expected eight candidate teams".into()); }
        let dex = Format::gen9_ou().dex;
        let mut rosters = [[0.;OPTIONS];3];
        let mut leads = [[0.;6];2];
        for (i,t) in candidates.iter().enumerate() {
            if t.sets.len()!=6 { return Err("incomplete team".into()); }
            for (j,mon) in t.sets.iter().enumerate() {
                let base = dex.species(mon.species).base_stats;
                rosters[0][i] += Stat::ALL.iter().map(|&s| f64::from(base[s])).sum::<f64>();
                for (k,v) in self.values(mon.species)?.iter().enumerate() {
                    rosters[1+k][i] += v.member;
                    if i==0 { leads[k][j] = v.lead; }
                }
            }
        }
        Ok((rosters.map(best),leads.map(best)))
    }
}

fn best<const N: usize>(values: [f64;N]) -> usize {
    (1..N).fold(0,|a,b| if values[b]>values[a] { b } else { a })
}

fn team(source: &Teams, key: u64) -> Result<Team> {
    source.generate(stream_seed(key,Stream::Teams))
}

fn roster(source: &Teams, key: u64) -> Result<[SpeciesId;6]> {
    let t = team(source,key)?;
    let mut ids = [SpeciesId::default();6];
    if ids.len()!=t.sets.len() { return Err("short team".into()); }
    for (id,mon) in ids.iter_mut().zip(&t.sets) { *id = details_species(mon.species); }
    ids.sort_unstable();
    Ok(ids)
}

fn check(bank: &Bank) -> Result<HashSet<[SpeciesId;6]>> {
    let source = Teams::gen9ou_sets()?;
    let mut seen = HashSet::new();
    let mut generated = 0;
    for seed in TRAIN {
        for key in [seed,seed ^ OPPONENT_MASK] {
            if key!=seed && TRAIN.contains(&key) { continue; }
            seen.insert(roster(&source,key)?);
            generated += 1;
        }
    }
    eprintln!("source_keys={generated} source_rosters={}",seen.len());
    for key in 629145600..629145627 { seen.insert(roster(&source,key)?); }
    for first in RETIRED.into_iter().chain(FIRST) {
        for key in first..first+((OPTIONS+1)*PAIRS) as u64 {
            let ids = roster(&source,key)?;
            for id in ids { bank.values(id)?; }
            if !seen.insert(ids) { return Err(format!("repeated evaluation roster {key}")); }
        }
    }
    eprintln!("unique_rosters={}",seen.len());
    Ok(seen)
}

fn main() -> Result<()> {
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [mode] if mode=="check" || mode=="trial" => {
            let bank = Bank::load(WEIGHTS)?;
            check(&bank)?;
            if mode=="trial" { matrix::run(&bank)?; }
            Ok(())
        }
        [mode,file] if mode=="leads" => {
            let bank = Bank::load(WEIGHTS)?;
            trainer::run(&bank,file)
        }
        [mode] if mode=="--help" || mode=="-h" => { println!("{HELP}"); Ok(()) }
        _ => Err(HELP.into()),
    }
}

#[test]
fn absent_leads_back_off_to_member_outcomes() {
    let balanced = Counts { n: 100, points: 100 };
    let strong = Counts { n: 256, points: 512 };
    assert_eq!(rating(strong,Counts::default()),Rating { member: 0.5, lead: 0.5 });
    assert_eq!(rating(balanced,strong),Rating { member: 0.,lead: 0.5 });
    assert_eq!(best([2.,3.,3.]),1);
}

#[test]
fn placebo_relabels_the_same_coefficients() {
    let bank = Bank::load(WEIGHTS).unwrap();
    let table = |i: usize| bank.0.values().map(|v| (v[i].member.to_bits(),v[i].lead.to_bits())).collect::<Vec<_>>();
    let (mut a,mut b) = (table(0),table(1));
    assert_ne!(a,b);
    a.sort_unstable();
    b.sort_unstable();
    assert_eq!(a,b);
    assert!(Bank::load(&WEIGHTS[1..]).is_err());
}

#[test]
fn registered_bond_is_scored_as_the_request_displays_it() {
    let source = Teams::gen9ou_sets().unwrap();
    let key = 619315200+9*18;
    let slate = (0..OPTIONS).map(|i| team(&source,key+i as u64).unwrap()).collect::<Vec<_>>();
    let bank = Bank::load(WEIGHTS).unwrap();
    let dex = Format::gen9_ou().dex;
    let bond = dex.species_by_name("Greninja-Bond").unwrap();
    assert!(slate.iter().flat_map(|t| &t.sets).any(|s| s.species==bond));
    assert_eq!(bank.values(bond).unwrap(),bank.values(dex.species_by_name("Greninja").unwrap()).unwrap());
    assert!(bank.select(&slate).is_ok());
}
