use pikapro::{BattleRng, Format, Seed, Team, data::{SpeciesId, to_id}};
use pikapro_protocol::details_species;
use porygon::{Teams, contract::{Fnv1a, Stream, stream_seed}, shard::hex, teams::OPPONENT_MASK};
use std::{collections::{BTreeMap, HashSet}, ops::Range};

pub(super) const WEIGHTS: &str = include_str!("../../../../probes/search/evidence/experience/weights.tsv");
pub(super) const FINGERPRINT: &str = "3aeb818d6d1689878e16dd5870bf6ceb1ddc94d901645d933a7c3347b17cb720";
const TRAIN: Range<u64> = 589824000..590824000;
const RETIRED: [u64;3] = [619315200,622592000,625868800];
pub(super) const FIRST: [u64;3] = [632422400,635699200,638976000];
pub(super) const OPTIONS: usize = 8;
pub(super) const PAIRS: usize = 8192;
pub(super) type Result<T> = std::result::Result<T,String>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Rating {
    pub(super) member: f64,
    pub(super) lead: f64,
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

pub(super) struct Bank(pub(super) BTreeMap<SpeciesId, [Rating;2]>);

impl Bank {
    pub(super) fn load(text: &str) -> Result<Self> {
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

    pub(super) fn values(&self, species: SpeciesId) -> Result<[Rating;2]> {
        self.0.get(&details_species(species)).copied().ok_or_else(|| format!("no rating for {species:?}"))
    }
}

pub(super) fn best<const N: usize>(values: [f64;N]) -> usize {
    (1..N).fold(0,|a,b| if values[b]>values[a] { b } else { a })
}

pub(super) fn team(source: &Teams, key: u64) -> Result<Team> {
    source.generate(stream_seed(key,Stream::Teams))
}

pub(super) fn roster(source: &Teams, key: u64) -> Result<[SpeciesId;6]> {
    let t = team(source,key)?;
    let mut ids = [SpeciesId::default();6];
    if ids.len()!=t.sets.len() { return Err("short team".into()); }
    for (id,mon) in ids.iter_mut().zip(&t.sets) { *id = details_species(mon.species); }
    ids.sort_unstable();
    Ok(ids)
}

pub(super) fn check(bank: &Bank) -> Result<HashSet<[SpeciesId;6]>> {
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
