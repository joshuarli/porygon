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

fn reserved() -> Result<(Reservation,String)> {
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
    Ok((schedule,text))
}

pub(super) fn plan(output: &Path) -> Result<()> {
    let (_,text) = reserved()?;
    write(output,&text)
}

fn write(output: &Path,text: &str) -> Result<()> {
    File::create_new(output).and_then(|mut file| file.write_all(text.as_bytes())).map_err(|e| e.to_string())
}

pub(super) const REPEAT: [(&str,u64,usize);4] = [
    ("x",796262400,8),("y",799539200,8),("a",802816000,64),("b",806092800,64),
];

#[path = "series.rs"]
mod series;

const GUARDED: [(&str,u64,usize);4] = [
    ("x",858521600,8),("y",861798400,8),("a",865075200,64),("b",868352000,64),
];

const V11: [(&str,u64,usize);4] = [
    ("x",894566400,8),("y",897843200,8),("a",901120000,64),("b",904396800,64),
];

#[derive(Clone,Copy,PartialEq,Eq,PartialOrd,Ord)]
pub(super) enum Through { Replies, Series, Guard, V11, Sampled, Children, Choices }

pub(super) fn reserve_replies(output: &Path, through: Through) -> Result<()> {
    write(output,&replies(through)?.1)
}

fn replies(through: Through) -> Result<(Reservation,String)> {
    let (mut schedule,_) = reserved()?;
    let mut text = String::from("window\tfirst\tpairs\tdistinct\n");
    let prior = [("joint-x",789708800,8),("joint-y",792985600,8)].into_iter().chain(REPEAT)
        .map(|(window,first,blocks)| (window,first,32*blocks));
    let direct = series::SERIES.into_iter().filter(|_| through>=Through::Series);
    let guard = std::iter::once(("guard-smoke",855244800,4))
        .chain(GUARDED.map(|(name,first,blocks)| (name,first,blocks*32)))
        .filter(|_| through>=Through::Guard);
    let v11 = std::iter::once(("v11-smoke",891289600,4))
        .chain(V11.map(|(name,first,blocks)| (name,first,blocks*32)))
        .filter(|_| through>=Through::V11);
    let sampled = series::SAMPLED.into_iter().filter(|_| through>=Through::Sampled);
    let children = series::REFIT.into_iter().chain(series::MASKED).filter(|_| through>=Through::Children);
    let choices = series::CHOICES.into_iter().filter(|_| through>=Through::Choices);
    for (window,first,n) in prior.chain(direct).chain(guard).chain(v11).chain(sampled).chain(children).chain(choices) {
        let draws = schedule.reserve(first,"sets",n,true)?;
        if !draws.into_iter().eq(first..first+n as u64) { return Err("replication seed drift".into()); }
        text.push_str(&format!("{window}\t{first}\t{n}\t{}\n",schedule.seen.len()));
    }
    Ok((schedule,text))
}

const COMPLETION: [(&str,u64,usize);5] = [
    ("smoke",1015808000,4),("calibration",1019084800,128),("confirmation",1022361600,128),
    ("a",1025638400,2048),("b",1028915200,2048),
];

fn complete_panel(r: &mut Reservation, stage: &str, first: u64, pairs: usize, out: &mut String) -> Result<()> {
    let size = pairs.min(32);
    if size==0 || !pairs.is_multiple_of(size) { return Err("invalid panel size".into()); }
    for (i,pool) in POOLS.into_iter().enumerate() {
        for (j,peer) in PEERS.into_iter().enumerate() {
            let base = first+32768*(2*i+j) as u64;
            let draws = r.reserve(base,pool,pairs,false)?;
            for (block,part) in draws.chunks_exact(size).enumerate() {
                let seeds = part.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
                out.push_str(&format!("{stage}\t{pool}\t{peer}\t{block}\t{seeds}\n"));
            }
        }
    }
    Ok(())
}

fn completion() -> Result<(Reservation,String)> {
    let (mut r,history) = replies(Through::Choices)?;
    let mut past = Fnv1a::new();
    past.write(history.as_bytes());
    eprintln!("previous={} windows={}",r.seen.len(),hex(&past.digest()));
    for seed in 72000..80192 {
        r.seen.insert(shown(super::roster(&r.uniform.generate(seed)?)));
    }
    let prior = r.seen.len();
    let mut text = "panel\tpool\tpeer\tblock\tseeds\n".to_owned();
    let mut expected = prior;
    for (stage,first,pairs) in COMPLETION {
        complete_panel(&mut r,stage,first,pairs,&mut text)?;
        expected+=pairs*2*POOLS.len()*PEERS.len();
        if r.seen.len()!=expected { return Err("overlapping completion panel".into()); }
    }
    let mut hash = Fnv1a::new();
    hash.write(text.as_bytes());
    let digest = hex(&hash.digest());
    eprintln!("prior={prior} distinct={expected} schedule={digest}");
    if digest!="9a3150fa72b34cca4397de43525bdf799da37422178112f10e6d989836519d25" {
        return Err("completed team reservation drift".into());
    }
    Ok((r,text))
}

pub(super) fn reserve_completion(output: &Path) -> Result<()> {
    write(output,&completion()?.1)
}

const PLATINUM: [(&str,u64,usize);2] = [("a",1032192000,320),("b",1035468800,320)];

const ENDURANCE: [(&str,u64,usize);2] = [("a",1038745600,384),("b",1042022400,384)];

fn fitted_windows(r: &mut Reservation, windows: [(&str,u64,usize);2]) -> Result<String> {
    let mut text = String::from("window\tfirst\tpairs\tdistinct\n");
    for (window,first,blocks) in windows {
        let pairs = 32*blocks;
        if !r.reserve(first,"sets",pairs,true)?.into_iter().eq(first..first+pairs as u64) {
            return Err("platinum draw drift".into());
        }
        text.push_str(&format!("{window}\t{first}\t{pairs}\t{}\n",r.seen.len()));
    }
    Ok(text)
}

pub(super) fn reserve_platinum(output: &Path) -> Result<()> {
    let (mut r,_) = completion()?;
    write(output,&fitted_windows(&mut r,PLATINUM)?)
}

pub(super) fn reserve_endurance(output: &Path) -> Result<()> {
    let (mut r,_) = completion()?;
    fitted_windows(&mut r,PLATINUM)?;
    write(output,&fitted_windows(&mut r,ENDURANCE)?)
}

fn allocation() -> Result<(Reservation,String)> {
    let (mut r,_) = completion()?;
    fitted_windows(&mut r,PLATINUM)?;
    fitted_windows(&mut r,ENDURANCE)?;
    let mut text = String::from("window\tfirst\tpairs\tdistinct\n");
    for (name,first,pairs) in series::ALLOCATION {
        if !r.reserve(first,"sets",pairs,true)?.into_iter().eq(first..first+pairs as u64) {
            return Err("allocation draw drift".into());
        }
        text.push_str(&format!("{name}\t{first}\t{pairs}\t{}\n",r.seen.len()));
    }
    Ok((r,text))
}

pub(super) fn reserve_allocation(output: &Path) -> Result<()> {
    write(output,&allocation()?.1)
}

const DEADLINE_SMOKE: u64 = 1064960000;

fn direct() -> Result<(Reservation,String)> {
    let (mut r,_) = allocation()?;
    let mut text = String::from("policy\twindow\tfirst\tpairs\tdistinct\n");
    let smoke = [("smoke",DEADLINE_SMOKE,4)];
    for (policy,windows) in [("v11",&smoke[..]),("marginal",&series::MARGINAL[..]),("depth",&series::DEPTH[..])] {
        for &(stage,first,n) in windows {
            if !r.reserve(first,"sets",n,true)?.into_iter().eq(first..first+n as u64) {
                return Err(format!("{policy} {stage} draw drift"));
            }
            text.push_str(&format!("{policy}\t{stage}\t{first}\t{n}\t{}\n",r.seen.len()));
        }
    }
    Ok((r,text))
}

pub(super) fn reserve_direct(output: &Path) -> Result<()> {
    write(output,&direct()?.1)
}

const CLOCKS: (u64,usize) = (1101004800,256);

fn clocks() -> Result<Reservation> {
    let (mut r,_) = direct()?;
    let (first,n) = CLOCKS;
    if !r.reserve(first,"sets",n,true)?.into_iter().eq(first..first+n as u64) {
        return Err("deadline window draw drift".into());
    }
    Ok(r)
}

pub(super) fn reserve_clocks(output: &Path) -> Result<()> {
    let r = clocks()?;
    let (first,n) = CLOCKS;
    write(output,&format!("first\tpairs\tdistinct\n{first}\t{n}\t{}\n",r.seen.len()))
}

fn tuning() -> Result<(Reservation,String)> {
    let mut r = clocks()?;
    let mut text = String::from("phase\twindow\tfirst\tpairs\tdistinct\n");
    for (phase,windows) in [("fit",&series::TUNING[..]),("test",&series::UPDATE[..])] {
        for &(name,first,pairs) in windows {
            if !r.reserve(first,"sets",pairs,true)?.into_iter().eq(first..first+pairs as u64) {
                return Err("reply tuning draw drift".into());
            }
            text.push_str(&format!("{phase}\t{name}\t{first}\t{pairs}\t{}\n",r.seen.len()));
        }
    }
    Ok((r,text))
}

pub(super) fn reserve_tuning(output: &Path) -> Result<()> {
    write(output,&tuning()?.1)
}

const B_START:u64=1140326400;
const WINDOW_STEP:u64=3276800;
const RETIRED:[u64;2]=[1140328184,1143611287];

pub(super) const SUCCESSOR: [(&str,u64,usize);5] = [
    ("smoke",1127219200,4),
    ("calibration",1130496000,512),
    ("confirmation",1133772800,512),
    ("a",1137049600,8192),
    ("b",B_START+WINDOW_STEP*RETIRED.len() as u64,8192),
];

fn intact_window(r:&mut Reservation, count:usize, text:&mut String) -> Result<(u64,Vec<u64>)> {
    let mut retired=Vec::new();
    for i in 0..16 {
        let start=B_START+WINDOW_STEP*i;
        let mut collision=None;
        for seed in start..start+count as u64 {
            for (seat,t) in super::pair(&r.sets,seed)?.iter().enumerate() {
                let roster=shown(super::roster(t));
                if !r.seen.insert(roster.clone()) {
                    collision.get_or_insert(seed);
                    eprintln!("retired draw={seed} seat={} repeated={roster:?}",seat+1);
                }
            }
        }
        let label=if collision.is_some() { "retired" } else { "b" };
        text.push_str(&format!("{label}\t{start}\t{count}\t{}\n",r.seen.len()));
        if let Some(seed)=collision { retired.push(seed); }
        else { return Ok((start,retired)); }
    }
    Err("no intact successor window".into())
}

pub(super) fn reserve_successor(output: &Path) -> Result<()> {
    let (mut r,_) = tuning()?;
    let mut text=String::from("window\tfirst\tpairs\tdistinct\n");
    for (stage,first,pairs) in SUCCESSOR {
        if stage=="b" {
            let (start,retired)=intact_window(&mut r,pairs,&mut text)?;
            if start!=first || retired!=RETIRED {
                return Err(format!("unregistered successor schedule: b={start} first collisions={retired:?}"));
            }
        } else {
            if !r.reserve(first,"sets",pairs,true)?.into_iter().eq(first..first+pairs as u64) {
                return Err(format!("successor {stage} draw drift"));
            }
            text.push_str(&format!("{stage}\t{first}\t{pairs}\t{}\n",r.seen.len()));
        }
    }
    write(output,&text)
}

#[test]
fn discard_whole_windows_and_exclude_even_rosters_after_a_collision() {
    let mut r=Reservation {sets:Teams::gen9ou_sets().unwrap(),uniform:Teams::gen9ou_uniform().unwrap(),
        seen:HashSet::new()};
    for (index,seat) in [(0,0),(1,1)] {
        let pair=super::pair(&r.sets,B_START+WINDOW_STEP*index).unwrap();
        r.seen.insert(shown(super::roster(&pair[seat])));
    }
    let mut rows=String::new();
    let actual=intact_window(&mut r,2,&mut rows).unwrap();
    assert_eq!(actual,(B_START+2*WINDOW_STEP,vec![B_START,B_START+WINDOW_STEP]));
    assert_eq!(rows.lines().map(|s|s.split('\t').next().unwrap()).collect::<Vec<_>>(),["retired","retired","b"]);
    assert_eq!(r.seen.len(),12);
    for i in 0..3 {
        assert!(r.reserve(B_START+WINDOW_STEP*i+1,"sets",1,true).is_err());
    }
}

#[test]
fn completion_reserves_both_rosters_for_every_opponent_and_rejects_partial_blocks() {
    let mut r = Reservation {
        sets:Teams::gen9ou_sets().unwrap(), uniform:Teams::gen9ou_uniform().unwrap(), seen:HashSet::new(),
    };
    let mut text = String::new();
    let (stage,first,pairs) = COMPLETION[0];
    assert!(complete_panel(&mut r,stage,first,33,&mut text).is_err());
    assert!(text.is_empty() && r.seen.is_empty());
    complete_panel(&mut r,stage,first,pairs,&mut text).unwrap();
    assert_eq!(text.lines().count(),6);
    assert_eq!(r.seen.len(),48);
    let mut more = String::new();
    complete_panel(&mut r,stage,first,pairs,&mut more).unwrap();
    assert_ne!(text,more);
    assert_eq!(r.seen.len(),96);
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

fn score_bound(hist: &[usize;5], threshold: f64) -> f64 {
    (1.+super::lower_at(hist,threshold))/2.
}

#[derive(Clone, Copy)]
pub(super) enum Phase { Calibration, Confirmation, Trial }

pub(super) fn external(root: &Path,phase: Phase) -> Result<()> {
    let windows: &[(&str,u64,usize)] = match phase {
        Phase::Calibration => &[("x",770048000,8)],
        Phase::Confirmation => &[("y",773324800,8)],
        Phase::Trial => &[("a",776601600,32),("b",779878400,32)],
    };
    let gate = matches!(phase,Phase::Trial).then_some(0.35);
    measure(root,windows,Challenger { name:"reserve",agent:AGENT,
        rival:super::FORECAST.opponent.1,driver:DRIVER,ceiling_ms:250,threshold:760.,gate })
}

pub(super) fn platinum(root: &Path) -> Result<()> {
    measure(root,&PLATINUM,Challenger { name:"fit",agent:V11_FITTED,
        rival:V11_RIVAL,driver:V11_DRIVER,ceiling_ms:250,threshold:800.,gate:Some(0.55) })
}

pub(super) fn endurance(root: &Path) -> Result<()> {
    measure(root,&ENDURANCE,Challenger { name:"fit",agent:V11_FITTED,
        rival:V11_RIVAL,driver:V11_DRIVER,ceiling_ms:500,threshold:1600.,gate:Some(0.55) })
}

struct Challenger {
    name: &'static str,
    agent: &'static str,
    rival: &'static str,
    driver: &'static str,
    ceiling_ms: u32,
    threshold: f64,
    gate: Option<f64>,
}

fn measure(root: &Path, windows: &[(&str,u64,usize)], player: Challenger) -> Result<()> {
    let expected = format!("{}-{}ns-{}",player.rival,u64::from(player.ceiling_ms)*1_000_000,player.driver);
    let mut matched = true;
    let mut cleared = true;
    for &(window,first,blocks) in windows {
        let mut cost = super::Cost::default();
        let mut hist = [0;5];
        let digits = blocks.saturating_sub(1).to_string().len().max(2);
        for b in 0..blocks {
            let dir = root.join(format!("{window}{b:0digits$}-{}",player.name));
            let values = super::read_archived(&dir,first+32*b as u64,32,player.agent,
                &expected,Some(&mut cost))?;
            for score in values { hist[(4.*score) as usize] += 1; }
        }
        let n = hist.iter().sum::<usize>();
        if n!=blocks*32 { return Err("missing challenger pair".into()); }
        let points = hist.iter().enumerate().map(|(k,n)| (k*n) as f64/2.).sum::<f64>();
        let score = points/(2*n) as f64;
        let lower = score_bound(&hist,player.threshold);
        matched &= cost.matched();
        cleared &= player.gate.is_none_or(|gate|lower>gate);
        println!("first={first} pairs={n} points={points} score={score:.8} lower={lower:.8} hist={hist:?} native_ns={} rival_us={} matched={}",
            cost.native_ns,cost.rival_us,cost.matched());
    }
    if !matched || !cleared { return Err("challenger gate failed".into()); }
    Ok(())
}

#[test]
fn score_bounds_use_pairs_and_map_the_two_extremes() {
    let score_bound = |hist| score_bound(hist,760.);
    assert!(score_bound(&[1024,0,0,0,0]).abs()<1e-12);
    assert!(score_bound(&[0,0,0,0,1024])>0.98);
    assert!(score_bound(&[650,0,0,0,350])<0.35);
    let split = score_bound(&[0,0,1024,0,0]);
    assert!(split>0.35 && split<0.5);
    assert!(split>score_bound(&[512,0,0,0,512]));
}

const REPLY_THRESHOLD: f64 = 600.;

const GUARD_THRESHOLD: f64 = 1200.;

fn external_bounds(scores: &[f64], threshold: f64) -> (f64,f64) {
    let mut hist = [0;5];
    for x in scores { hist[(4.*x) as usize] += 1; }
    let low = super::lower_at(&hist,threshold);
    hist.reverse();
    let high = -super::lower_at(&hist,threshold);
    ((1.+low)/2.,(1.+high)/2.)
}

fn comparable(costs: &[super::Cost;3]) -> bool {
    costs.iter().all(|c| c.matched())
        && costs[1..].iter().all(|c| super::matched_challengers(c.native_ns,costs[0].native_ns))
        && super::matched_challengers(costs[2].native_ns,costs[1].native_ns)
}

pub(super) fn repeat(root: &Path,phase: Phase) -> Result<()> {
    let trial = &super::REPLIES;
    let policies = [trial.base.replace("PacedVisits(10)","PacedVisits(11)"),
        format!("{}{}",trial.base,trial.arms[1].1),format!("{}{}",trial.base,trial.arms[2].1)];
    check_replies(root,phase,&REPEAT,policies,trial.opponent,trial.driver,REPLY_THRESHOLD)
}

pub(super) fn guard(root: &Path,phase: Phase) -> Result<()> {
    let policies = [
        "projection-PacedVisits(11)-91743f6c4b9acabe9d6f11182d8edcd069819a06d65ef27ab0b7eabd298d43c1-guarded".to_string(),
        "projection-PacedVisits(10)-91743f6c4b9acabe9d6f11182d8edcd069819a06d65ef27ab0b7eabd298d43c1-raw-replies-5-7fae92b9a556329b639ec43d75c2c2cbb4688958aea7de45c3fb25707002403d-guarded".to_string(),
        "projection-PacedVisits(10)-91743f6c4b9acabe9d6f11182d8edcd069819a06d65ef27ab0b7eabd298d43c1-fitted-replies-5-7fae92b9a556329b639ec43d75c2c2cbb4688958aea7de45c3fb25707002403d-guarded".to_string(),
    ];
    check_replies(root,phase,&GUARDED,policies,super::REPLIES.opponent,DRIVER,GUARD_THRESHOLD)
}

const V11_FITTED: &str = "projection-PacedVisits(10)-d1b34f53c5251871f58852fb80af29521437c0b7bebe82ae38cfe16c37c68dd9-fitted-replies-5-20b0fb73327f38bef54eedc254ddc5582cd852ea19633c74b9bbd910a69b52cf-guarded";
const V11_RIVAL: &str = "fp-v11-213910246658a1ee3683428686261b8a815b6b6753903aac716b8d99bf0abc34-8f541f80-revive-first-5ms-324fa0a8c6677b08f2c821d1b2564f11bbc77b9dd0892180a2e3d81d166b1256";
const V11_DRIVER: &str = "e875d28256354e22eb570ed679939ffe3090432de81fa0b9d09fdf8c7d87179e";

pub(super) fn v11(root: &Path,phase: Phase) -> Result<()> {
    let policies = [
        "projection-PacedVisits(11)-d1b34f53c5251871f58852fb80af29521437c0b7bebe82ae38cfe16c37c68dd9-guarded".to_string(),
        "projection-PacedVisits(10)-d1b34f53c5251871f58852fb80af29521437c0b7bebe82ae38cfe16c37c68dd9-raw-replies-5-20b0fb73327f38bef54eedc254ddc5582cd852ea19633c74b9bbd910a69b52cf-guarded".to_string(),
        V11_FITTED.to_string(),
    ];
    check_replies(root,phase,&V11,policies,("v11",V11_RIVAL),V11_DRIVER,2400.)
}

fn check_replies(root: &Path,phase: Phase,plan: &[(&str,u64,usize);4],policies: [String;3],
                 rival: (&str,&str),driver: &str,threshold: f64) -> Result<()> {
    let trial = &super::REPLIES;
    let windows = match phase {
        Phase::Calibration => &plan[..1],
        Phase::Confirmation => &plan[1..2],
        Phase::Trial => &plan[2..],
    };
    let mut matched = true;
    let mut cleared = true;
    for &(window,first,blocks) in windows {
        let mut scores: [Vec<f64>;3] = Default::default();
        let mut costs: [super::Cost;3] = Default::default();
        for block in 0..blocks {
            for (i,(name,_)) in trial.arms.iter().enumerate() {
                let dir = root.join(format!("{window}{block:02}-{name}"));
                scores[i].extend(super::read_measured(&dir,first+32*block as u64,32,&policies[i],
                    rival.1,driver,Some(&mut costs[i]))?);
            }
        }
        let passed = comparable(&costs);
        matched &= passed;
        println!("first={first} pairs={} matched={passed}",blocks*32);
        for (i,(name,_)) in trial.arms.iter().enumerate() {
            let cost = &costs[i];
            println!("{name} native_ns={} rival_us={} vs_{}={}",cost.native_ns,cost.rival_us,rival.0,cost.matched());
            if matches!(phase,Phase::Trial) {
                let (lower,upper) = external_bounds(&scores[i],threshold);
                let points = 2.*scores[i].iter().sum::<f64>();
                let score = points/(2*scores[i].len()) as f64;
                println!("points={points} score={score:.8} lower={lower:.8} upper={upper:.8}");
                if i==2 { cleared &= lower>0.50; }
            }
        }
        if matches!(phase,Phase::Trial) {
            for (i,(name,_)) in trial.arms[..2].iter().enumerate() {
                cleared &= super::report(&format!("{window}/fit-{name}"),&scores[2],&scores[i],|_| true,0.,threshold);
            }
        }
    }
    if !matched || !cleared { return Err(format!("reply replication failed: matched={matched} cleared={cleared}")); }
    Ok(())
}

#[test]
fn reply_costs_must_match_each_other_and_external_cpu() {
    let cost = |n| super::Cost { native_ns:n*1000u128,rival_us:100 };
    assert!(comparable(&[cost(100),cost(100),cost(105)]));
    assert!(!comparable(&[cost(100),cost(95),cost(105)]));
    assert!(!comparable(&[cost(96),cost(96),cost(102)]));
    assert!(!comparable(&[cost(106),cost(106),cost(106)]));
}

#[test]
fn reply_score_interval_reflects_swapped_seats_and_draws() {
    let scores = [0.,0.25,0.5,0.75,1.].repeat(400);
    let (lo,hi) = external_bounds(&scores,REPLY_THRESHOLD);
    assert!(external_bounds(&scores,GUARD_THRESHOLD).0<lo);
    assert!(lo<0.5 && (1.-lo-hi).abs()<1e-10);
    assert!(external_bounds(&[0.5;2000],REPLY_THRESHOLD).0>lo);
    assert!(external_bounds(&[0.5,0.5,0.75].repeat(680),REPLY_THRESHOLD).0>0.5);
}

#[test]
fn all_ou_replications_reserve_non_overlapping_team_draws() {
    let mut used = HashSet::new();
    let mut insert = |first,n| {
        for seed in first..first+n as u64 { assert!(used.insert(seed),"duplicate draw {seed}"); }
    };
    for (_,first,n) in series::SERIES.into_iter().chain(series::SAMPLED).chain(series::REFIT).chain(series::MASKED).chain(series::CHOICES)
        .chain(series::ALLOCATION).chain(series::MARGINAL).chain(series::DEPTH)
        .chain(series::TUNING).chain(series::UPDATE).chain(SUCCESSOR) {
        insert(first,n);
    }
    for first in [855244800,891289600,DEADLINE_SMOKE] { insert(first,4); }
    for windows in [REPEAT,GUARDED,V11] {
        for (_,first,blocks) in windows { insert(first,32*blocks); }
    }
    for (_,first,blocks) in PLATINUM.into_iter().chain(ENDURANCE) { insert(first,32*blocks); }
    let allocation = 4+2*256+1024+2*2048;
    let direct = 2*(4+2*256+2*4096);
    insert(CLOCKS.0,CLOCKS.1);
    for i in 0..RETIRED.len() { insert(B_START+WINDOW_STEP*i as u64,8192); }
    let tuning = 32+4096+4+2*256+2*4096;
    let original = 3*(2*256+2*2048)+5*(4+2*256+2*1024)+4096+1024+12+20480+24576;
    assert_eq!(used.len(),original+allocation+direct+CLOCKS.1+tuning+4+2*512+2*8192+8192*RETIRED.len());
    assert!(used.iter().all(|seed| !used.contains(&(seed ^ super::OPPONENT_MASK))));
}

#[test]
fn platinum_requires_fresh_draws_and_evidence_above_fifty_five() {
    assert!(score_bound(&[4608,0,0,0,5632],800.)<0.55);
    assert!(score_bound(&[4096,0,0,0,6144],800.)>0.55);
    let mut r = Reservation {sets:Teams::gen9ou_sets().unwrap(),uniform:Teams::gen9ou_uniform().unwrap(),
        seen:HashSet::new()};
    assert!(score_bound(&[5529,0,0,0,6759],1600.)<0.55);
    assert!(score_bound(&[4915,0,0,0,7373],1600.)>0.55);
    for (_,first,_) in PLATINUM.into_iter().chain(ENDURANCE) {
        assert_eq!(r.reserve(first,"sets",32,true).unwrap(),(first..first+32).collect::<Vec<_>>());
        assert!(r.reserve(first^super::OPPONENT_MASK,"sets",1,true).is_err());
    }
}
