use super::{Outcome,Shard,SideId,Teams,deadline::{Costs,Game,HEADER,TAG},visit_receipt};
use porygon::{Runner,agents::Random,contract::{Decision,Fnv1a,Stream,stream_seed},teams::OPPONENT_MASK};
use std::{fs,io::{BufRead,BufReader},path::Path};

type Result<T> = std::result::Result<T,String>;

fn record(game: &mut Game, row: &str, seed: u64, me: SideId, d: &Decision) -> Result<()> {
    let (key,cpu)=row.rsplit_once('\t').ok_or("missing measurement")?;
    if key!=format!("{seed}\t{me:?}\t{}\t{:?}",d.request,d.side) { return Err("clock key drift".into()); }
    let ns=cpu.parse().map_err(|_|"invalid process CPU")?;
    game.record(d.request,d.side,ns)
}

fn identity(header: &str) -> Result<(&str,&str)> {
    let fields=header.split('\t').collect::<Vec<_>>();
    let ["experimental-pairs-1",_,policy,opponent]=fields.as_slice() else { return Err("malformed pairs header".into()); };
    let (rival,driver)=opponent.rsplit_once('-').ok_or("missing arena revision")?;
    if !policy.starts_with("projection-") || !policy.ends_with("-guarded")
        || !rival.starts_with("fp-v11-") || !rival.ends_with(&format!("-{TAG}")) {
        return Err("expected adjudicated projection against v11".into());
    }
    porygon::shard::parse_hex32(driver)?;
    Ok((policy,opponent))
}

fn replay(source: &Teams, tape: &Shard) -> Result<()> {
    let teams=[
        source.generate(stream_seed(tape.match_seed,Stream::Teams))?,
        source.generate(stream_seed(tape.match_seed^OPPONENT_MASK,Stream::Teams))?,
    ];
    let check=Runner::new([&Random,&Random]).run(teams,tape.match_seed,Some(&tape.decisions))?;
    if check.outcome!=tape.outcome || check.turns!=tape.turns || check.decisions!=tape.decisions {
        return Err("terminal or command drift".into());
    }
    Ok(())
}

const SIZE: usize = 32;
const THRESHOLD: f64 = 6400.;

struct Window<'a> {
    source: Teams,
    id: &'a str,
    show_scores: bool,
    digest: Fnv1a,
    costs: [Costs;2],
    terminal: [usize;5],
    adjusted: [usize;5],
    affected: Vec<String>,
}

fn points(hist: &[usize;5]) -> f64 {
    hist.iter().enumerate().map(|(i,n)|i*n).sum::<usize>() as f64/2.
}

fn bounds(hist: &[usize;5]) -> (f64,f64) {
    let mut reverse=*hist;
    reverse.reverse();
    ((1.+super::lower_at(hist,THRESHOLD))/2.,(1.-super::lower_at(&reverse,THRESHOLD))/2.)
}

fn half_points(outcome: Outcome, me: SideId) -> Result<usize> {
    Ok(match outcome {
        Outcome::P1 => 2*usize::from(me==SideId::P1),
        Outcome::P2 => 2*usize::from(me==SideId::P2),
        Outcome::Draw => 1,
        Outcome::Aborted => return Err("incomplete deadline game".into()),
    })
}

impl<'a> Window<'a> {
    fn new(id:&'a str, show_scores:bool) -> Result<Self> {
        Ok(Self {source:Teams::gen9ou_sets()?,id,show_scores,digest:Fnv1a::new(),
            costs:[Costs::default();2],terminal:[0;5],adjusted:[0;5],affected:Vec::new()})
    }

    fn clocks(&self) -> bool {
        self.costs.iter().all(Costs::reliable) && self.costs[0].matched(&self.costs[1])
    }

    fn report(&self) {
        let [a,b]=self.costs;
        println!("challenger={a:?} reliable={}",a.reliable());
        println!("rival={b:?} reliable={}",b.reliable());
        println!("matched={}",a.matched(&b));
    }

    fn score(&self, floor: f64) -> bool {
        let mut both=true;
        for (name,hist) in [("terminal",&self.terminal),("adjudicated",&self.adjusted)] {
            let n=hist.iter().sum::<usize>();
            let (lower,upper)=bounds(hist);
            let pts=points(hist);
            let rate=pts/(2.*n as f64);
            let passed=n>0 && lower>floor;
            println!("{name} points={pts} score={rate:.8} lower={lower:.8} upper={upper:.8} hist={hist:?} above_target={passed}");
            both &= passed;
        }
        both
    }

    fn block(&mut self, dir:&Path, first:u64, size:usize, receipt:&str) -> Result<()> {
        let header=receipt.lines().next().ok_or("missing header")?;
        let (policy,opponent)=identity(header)?;
        if header.split('\t').nth(1)!=Some(self.id) { return Err("window identity drift".into()); }
        self.digest.write(receipt.as_bytes());
        let file=fs::File::open(dir.join("decisions.tsv")).map_err(|e|e.to_string())?;
        let mut rows=BufReader::new(file).lines().map(|r|r.map_err(|e|e.to_string()));
        if rows.next().ok_or("missing clock header")??!=HEADER { return Err("wrong clock header".into()); }
        let mut pair=0;
        let scores=visit_receipt(dir,receipt,first,size,policy,opponent,|tape,me|{
            replay(&self.source,tape)?;
            let seed=tape.match_seed;
            let mut timing=Game::default();
            for d in &tape.decisions {
                let row=rows.next().ok_or("short clock file")??;
                record(&mut timing,&row,seed,me,d)?;
                self.digest.write(row.as_bytes());
                self.digest.write(b"\n");
            }
            let adjusted=timing.adjudicate(tape.outcome)?;
            for (i,side) in [me,me.foe()].into_iter().enumerate() {
                let j=side.index();
                self.costs[i].add(timing.costs[j]);
                if let Some(first)=timing.first[j] {
                    let mut line=format!("late seed={seed} challenger={me:?} side={side:?} first={first}");
                    if self.show_scores { line.push_str(&format!(" terminal={:?} adjudicated={adjusted:?}",tape.outcome)); }
                    self.affected.push(line);
                }
            }
            pair+=half_points(adjusted,me)?;
            if me==SideId::P2 {
                self.adjusted[pair]+=1;
                pair=0;
            }
            Ok(())
        })?;
        if rows.next().is_some() { return Err("extra decision time".into()); }
        for score in scores { self.terminal[(score*4.) as usize]+=1; }
        Ok(())
    }
}

pub(super) fn audit(dir: &Path) -> Result<()> {
    let receipt=fs::read_to_string(dir.join("pairs.tsv")).map_err(|e|e.to_string())?;
    let id=receipt.lines().next().and_then(|h|h.split('\t').nth(1)).ok_or("missing header")?;
    let first=receipt.lines().nth(2).and_then(|r|r.split_once('\t')).and_then(|(s,_)|s.parse().ok())
        .ok_or("missing first seed")?;
    let size=receipt.lines().count()-2;
    if !(1..=10000).contains(&size) { return Err("invalid panel size".into()); }
    let mut window=Window::new(id,true)?;
    window.block(dir,first,size,&receipt)?;
    for line in &window.affected { println!("{line}"); }
    println!("first={first} pairs={size} terminal={} adjudicated={}",points(&window.terminal),points(&window.adjusted));
    window.report();
    Ok(())
}

pub(super) fn window(id:&str, first:u64, pairs:usize, gate:&str, dir:&Path) -> Result<()> {
    let target=match gate {
        "costs" => None,
        "35" | "50" | "55" | "60" | "70" => Some(gate.parse::<f64>().map_err(|_|"invalid target")?/100.),
        _ => return Err("expected costs or a milestone percentage".into()),
    };
    porygon::shard::parse_hex32(id)?;
    if pairs==0 || first.checked_add(pairs as u64).is_none() { return Err("invalid window range".into()); }
    let blocks=pairs.div_ceil(SIZE);
    let entries=fs::read_dir(dir).map_err(|e|e.to_string())?;
    for entry in entries {
        let name=entry.map_err(|e|e.to_string())?.file_name().into_string().map_err(|_|"expected numeric block")?;
        let i=name.parse::<usize>().map_err(|_|"unexpected window entry")?;
        if i>=blocks || name!=format!("{i:04}") { return Err("unexpected block".into()); }
    }
    let mut window=Window::new(id,target.is_some())?;
    for i in 0..blocks {
        let path=dir.join(format!("{i:04}"));
        let text=fs::read_to_string(path.join("pairs.tsv")).map_err(|e|format!("block {i}: {e}"))?;
        let offset=i*SIZE;
        window.block(&path,first+offset as u64,(pairs-offset).min(SIZE),&text)
            .map_err(|e|format!("block {i}: {e}"))?;
    }
    if window.terminal.iter().sum::<usize>()!=pairs || window.adjusted.iter().sum::<usize>()!=pairs {
        return Err("missing window results".into());
    }
    for line in &window.affected { println!("{line}"); }
    println!("id={id} first={first} pairs={pairs} blocks={blocks} digest={}",porygon::shard::hex(&window.digest.digest()));
    window.report();
    let passed=target.is_none_or(|floor|window.score(floor));
    if !window.clocks() || !passed { return Err("deadline window failed".into()); }
    Ok(())
}

#[test]
fn require_all_clock_keys_in_recorded_order_and_nonnegative_process_time() {
    let mut game=Game::default();
    let d=Decision {request:3,side:SideId::P1,choice:"move 1".into()};
    let mut add=|text|record(&mut game,text,41,SideId::P2,&d);
    for row in ["41\tP2\t2\tP1\t10","41\tP1\t3\tP1\t10","40\tP2\t3\tP1\t10",
                "41\tP2\t3\tP2\t10","41\tP2\t3\tP1\t-1","41\tP2\t3\tP1\t0\t10"] {
        assert!(add(row).is_err());
    }
    let valid="41\tP2\t3\tP1\t250000001";
    add(valid).unwrap();
    assert!(add(valid).is_err());
    assert_eq!(game.first,[Some(3),None]);
}

#[test]
fn never_regrade_an_archive_collected_under_a_strict_cap() {
    let valid=format!("experimental-pairs-1\tid\tprojection-fit-guarded\tfp-v11-test-{TAG}-{}","a".repeat(64));
    assert!(identity(&valid).is_ok());
    for old in ["250000000ns","500000000ns","0ns"] { assert!(identity(&valid.replace(TAG,old)).is_err()); }
    assert!(identity(&valid.replace("fp-v11","fp-v10")).is_err());
    assert!(identity(&valid[..valid.len()-1]).is_err());
}

#[test]
fn both_paired_bounds_must_clear_the_floor_independent_of_clocks() {
    let mut window=Window::new("id",true).unwrap();
    let tied=[0,0,1024,0,0];
    let won=[0,0,0,0,1024];
    let lost=[1024,0,0,0,0];
    assert_eq!(points(&tied),1024.);
    assert_eq!(points(&[20,1,2,3,4]),15.);
    assert!(bounds(&tied).0<0.5 && bounds(&tied).1>0.5);
    assert!(bounds(&won).0>0.9 && bounds(&lost).1<0.1);
    window.terminal=won;
    window.adjusted=tied;
    assert!(!window.score(0.5));
    window.terminal=tied;
    window.adjusted=won;
    assert!(!window.score(0.5));
    window.terminal=won;
    assert!(window.score(0.5));
    assert!(!window.clocks());
    window.costs=[Costs { decisions:1000,cpu_ns:5_000_000_000,late:1,..Costs::default() };2];
    assert!(window.clocks());
    window.costs[0].late+=1;
    assert!(!window.clocks());
    window.costs[0].late=0;
    window.costs[1].cpu_ns*=2;
    assert!(!window.clocks());
}

#[test]
fn adjudicated_points_follow_the_challenger_across_seats() {
    for side in SideId::BOTH {
        assert_eq!(half_points(Outcome::P1,side).unwrap()+half_points(Outcome::P2,side).unwrap(),2);
        assert_eq!(half_points(Outcome::Draw,side).unwrap(),1);
        assert!(half_points(Outcome::Aborted,side).is_err());
    }
    assert_eq!(half_points(Outcome::P2,SideId::P2).unwrap(),2);
    assert_eq!(half_points(Outcome::P2,SideId::P1).unwrap(),0);
}
