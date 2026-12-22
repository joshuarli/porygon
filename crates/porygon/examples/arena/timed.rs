use super::{Outcome,Shard,SideId,Teams,deadline::{Costs,Game,HEADER,TAG},visit_archived};
use porygon::{Runner,agents::Random,contract::{Decision,Stream,stream_seed},teams::OPPONENT_MASK};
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

pub(super) fn audit(dir: &Path) -> Result<()> {
    let receipt=fs::read_to_string(dir.join("pairs.tsv")).map_err(|e|e.to_string())?;
    let (policy,opponent)=identity(receipt.lines().next().ok_or("missing header")?)?;
    let first=receipt.lines().nth(2).and_then(|r|r.split_once('\t')).and_then(|(s,_)|s.parse().ok())
        .ok_or("missing first seed")?;
    let size=receipt.lines().count()-2;
    if !(1..=10000).contains(&size) { return Err("invalid panel size".into()); }
    let file=fs::File::open(dir.join("decisions.tsv")).map_err(|e|e.to_string())?;
    let mut rows=BufReader::new(file).lines().map(|r|r.map_err(|e|e.to_string()));
    if rows.next().ok_or("missing clock header")??!=HEADER { return Err("wrong clock header".into()); }
    let source=Teams::gen9ou_sets()?;
    let mut costs=[Costs::default();2];
    let mut points=0.;
    let mut affected=Vec::new();
    let scores=visit_archived(dir,first,size,policy,opponent,|tape,me|{
        replay(&source,tape)?;
        let seed=tape.match_seed;
        let mut timing=Game::default();
        for d in &tape.decisions { record(&mut timing,&rows.next().ok_or("short clock file")??,seed,me,d)?; }
        let adjusted=timing.adjudicate(tape.outcome)?;
        for (i,side) in [me,me.foe()].into_iter().enumerate() {
            let j=side.index();
            costs[i].add(timing.costs[j]);
            if let Some(first)=timing.first[j] {
                affected.push(format!("late seed={seed} challenger={me:?} side={side:?} first={first} terminal={:?} adjudicated={adjusted:?}",tape.outcome));
            }
        }
        points+=match adjusted {
            Outcome::P1 => f64::from(me==SideId::P1),
            Outcome::P2 => f64::from(me==SideId::P2),
            Outcome::Draw => 0.5,
            Outcome::Aborted => return Err("incomplete deadline game".into()),
        };
        Ok(())
    })?;
    if rows.next().is_some() { return Err("extra decision time".into()); }
    let [a,b]=costs;
    for line in affected { println!("{line}"); }
    println!("first={first} pairs={size} terminal={} adjudicated={points}",2.*scores.iter().sum::<f64>());
    println!("challenger={a:?} reliable={}",a.reliable());
    println!("rival={b:?} reliable={}",b.reliable());
    println!("matched={}",a.matched(&b));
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
