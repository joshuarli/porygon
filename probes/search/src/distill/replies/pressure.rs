use super::{Choice,DRAWS,LegalActions,PlayerView,Reply,Slate,State,distribution,live,pilot,projected,recorded};
use super::{Forecast,MctsResult,Result,allocation::Trials,report};
use super::super::{SideId,Teams,fit,generation};
use std::{fmt::Write,io::{self,Write as _},path::Path};

pub(crate) const FIELDS: &str = "actual\tmass\tsupport\tretained\tmove\tmoves\tkept_moves\ttera\tteras\tkept_teras\tswitch\tswitches\tkept_switches\tidle\tidles\tkept_idles";

#[derive(Debug,PartialEq,Eq)]
pub(crate) struct Label(Reply);

impl Label {
    pub(crate) fn switch(&self) -> Option<&str> {
        if let Reply::Switch(target)=&self.0 { Some(target) } else { None }
    }
}

pub(crate) fn label(view: &PlayerView<'_>, choice: Choice) -> Option<Label> {
    recorded(view,choice).map(Label)
}

fn class(reply: &Reply) -> usize {
    match reply {
        Reply::Move(_,false) => 0, Reply::Move(_,true) => 1, Reply::Switch(_) => 2, Reply::Idle => 3,
    }
}

#[derive(Default)]
struct Count {
    probability: f64,
    offered: usize,
    kept: usize,
}

pub(crate) struct Menu {
    rows: Vec<(Reply,Count)>,
}

pub(crate) fn probe(worlds: Vec<State>, legal: &LegalActions, key: u64) -> Option<Menu> {
    if worlds.len()!=DRAWS { return None; }
    let mut slate = Slate::default();
    let mut samples = Vec::with_capacity(DRAWS);
    for (i,state) in worlds.into_iter().enumerate() {
        let (result,_) = pilot(&state,legal,key,i)?;
        slate.record(&state.side_two,&result,0)?;
        samples.push((state,result));
    }
    let forecast = slate.features()?;
    let p = distribution(&live::frozen()?,&forecast.rows);
    measure(&samples,&forecast,&p)
}

fn measure(samples: &[(State,MctsResult)], forecast: &Forecast, p: &[f64]) -> Option<Menu> {
    let mut rows: Vec<_> = forecast.actions.iter().cloned().zip(p.iter().map(|&probability|
        Count { probability,..Count::default() })).collect();
    for (state,result) in samples {
        let keep = forecast.restrict(p,state,result,live::KEEP,true)?;
        for entry in &result.s2 {
            let reply = projected(&state.side_two,entry.move_choice)?;
            let i = forecast.actions.binary_search(&reply).ok()?;
            let count = &mut rows[i].1;
            count.offered += 1;
            count.kept += usize::from(keep.contains(&entry.move_choice));
        }
    }
    Some(Menu { rows })
}

impl Menu {
    pub(crate) fn describe(&self, played: &Label) -> String {
        let mut groups: [Count;4] = Default::default();
        let missing = Count::default();
        let mut actual = &missing;
        for (reply,row) in &self.rows {
            let total = &mut groups[class(reply)];
            total.probability += row.probability;
            total.offered += row.offered;
            total.kept += row.kept;
            if *reply==played.0 { actual=row; }
        }
        let mut line = format!("{}\t{:.9}\t{}\t{}",class(&played.0),actual.probability,actual.offered,actual.kept);
        for c in groups {
            write!(line,"\t{:.9}\t{}\t{}",c.probability,c.offered,c.kept).unwrap();
        }
        line
    }
}

pub(in crate::distill) fn run(split: &str, path: &Path) -> Result<()> {
    let source = Teams::gen9ou_sets()?;
    let engine = generation::parent()?;
    let mut attempts = 0;
    let mut scored = 0;
    println!("seed\tseat\trequest\t{FIELDS}");
    fit::read(&source,&generation::corpus()?,path,generation::seeds(split)?,
        fit::Purpose::Generation(None),|seed,report| {
            let tape = report.tape.ok_or("missing fitted self-play tape")?;
            for me in SideId::BOTH {
                let (n,labels) = report::observations(&source,&tape,me,|v,legal,key| {
                    let Some(trial) = Trials::new(&engine,v,legal,key) else { return Ok(None); };
                    measure(&trial.worlds,&trial.forecast,&trial.probabilities)
                        .map(Some).ok_or_else(||"invalid reply menu".into())
                })?;
                attempts+=n;
                scored+=labels.len();
                for (request,menu,played) in labels {
                    println!("{seed}\t{me:?}\t{request}\t{}",menu.describe(&Label(played)));
                }
            }
            Ok(())
        })?;
    eprintln!("{split} scored={scored} attempts={attempts}");
    io::stdout().flush()?;
    Ok(())
}

#[test]
fn unrevealed_switch_targets_and_tera_are_distinct_from_matching_classes() {
    let menu = Menu { rows:vec![
        (Reply::Move("A".into(),false),Count { probability:0.6,offered:5,kept:5 }),
        (Reply::Move("A".into(),true),Count { probability:0.1,offered:5,kept:0 }),
        (Reply::Switch("B".into()),Count { probability:0.3,offered:2,kept:1 }),
    ] };
    let tera = menu.describe(&Label(Reply::Move("A".into(),true)));
    assert!(tera.starts_with("1\t0.100000000\t5\t0\t0.600000000\t5\t5"));
    let missing = menu.describe(&Label(Reply::Switch("C".into())));
    assert!(missing.starts_with("2\t0.000000000\t0\t0\t"));
    assert!(missing.contains("\t0.300000000\t2\t1\t"));
}
