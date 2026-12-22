use super::{Format,PlayerView,Reply,Result,distribution,fit_softmax,norm,report};
use super::super::{SideId,Teams,fit,generation,hex};
use crate::intervention::{estimate,lower_at};
use pikapro::data::{Effectiveness,SpeciesId,Stat,TypeSet};
use std::{fs,io::{BufWriter,Write},path::Path};

const WIDTH:usize=10;
type Row=[f64;WIDTH];

#[derive(Clone,Copy)]
pub(crate) struct Threat {
    types:TypeSet,
    speed:u8,
    physical:bool,
}

fn pressure(attack:TypeSet, defend:TypeSet) -> [f64;2] {
    let damage=|ty:pikapro::data::Type| match ty.against_set(defend) {
        Effectiveness::Exp(n) => f64::from(n),
        Effectiveness::Immune => -3.,
    };
    let a=damage(attack.primary);
    let b=attack.secondary.map_or(a,damage);
    [a.max(b),a.min(b)]
}

impl Threat {
    pub(crate) fn public(v:&PlayerView<'_>) -> Option<Self> {
        let types=v.public.types(v.me,0)?;
        let data=v.public.config.dex.species(v.my_side().active(0)?.1.species);
        let stats=data.base_stats;
        Some(Self {types,speed:stats[Stat::Spe],physical:stats[Stat::Atk]>=stats[Stat::SpA]})
    }

    pub(crate) fn features(self, candidate:SpeciesId) -> Row {
        let data=Format::gen9_ou().dex.species(candidate);
        let stats=data.base_stats;
        let stat=|s|f64::from(stats[s])/128.;
        let [risk,other]=pressure(self.types,data.types);
        let [hit,_]=pressure(data.types,self.types);
        let faster=stats[Stat::Spe]>self.speed;
        [risk,other,hit,f64::from(faster),f64::from(faster && hit>0.),
         stat(Stat::Hp),stat(if self.physical { Stat::Def } else { Stat::SpD }),
         stat(Stat::Atk).max(stat(Stat::SpA)),stat(Stat::Spe),f64::from(risk<0.)]
    }
}

struct Menu {
    names:Vec<String>,
    rows:Vec<Row>,
}

impl Menu {
    fn public(v:&PlayerView<'_>) -> Option<Self> {
        let threat=Threat::public(v)?;
        let side=v.foe_side();
        let active=usize::from(side.active(0)?.0);
        let mut names=Vec::new();
        let mut rows=Vec::new();
        for (i,m) in side.mons.iter().enumerate() {
            if i==active || m.is_fainted() { continue; }
            names.push(norm(v.public.config.dex.species(m.species).name));
            rows.push(threat.features(m.species));
        }
        Some(Self {names,rows})
    }

    fn target(&self, name:&str) -> Option<usize> {
        let mut matched=self.names.iter().enumerate().filter(|(_,s)|s.as_str()==name);
        let (i,_)=matched.next()?;
        matched.next().is_none().then_some(i)
    }
}

struct Observation {
    me:SideId,
    request:u32,
    rows:Vec<Row>,
    target:Option<usize>,
}

struct Game {
    seed:u64,
    switches:Vec<Observation>,
}

fn read(split:&str, path:&Path) -> Result<(Vec<Game>,String)> {
    let source=Teams::gen9ou_sets()?;
    let mut games=Vec::new();
    let mut digest=fit::read(&source,&generation::corpus()?,path,generation::seeds(split)?,
        fit::Purpose::Generation(None),|seed,report| {
            let tape=report.tape.ok_or("missing fitted self-play tape")?;
            let mut switches=Vec::new();
            for me in SideId::BOTH {
                let (_,labels)=report::observations(&source,&tape,me,|v,_,_| {
                    Ok(Some(Menu::public(v).ok_or("missing public switch context")?))
                })?;
                for (request,menu,reply) in labels {
                    let Reply::Switch(name)=reply else { continue; };
                    let target=menu.target(&name);
                    switches.push(Observation {me,request,rows:menu.rows,target});
                }
            }
            games.push(Game {seed,switches});
            Ok(())
        })?;
    digest.write(include_bytes!("switches.rs"));
    digest.write(include_bytes!("report.rs"));
    digest.write(include_bytes!("../replies.rs"));
    Ok((games,hex(&digest.digest())))
}

fn fit_weights(games:&[Game]) -> Result<Row> {
    let samples=games.iter().flat_map(|g|&g.switches).filter_map(|s|Some((s.rows.as_slice(),s.target?)));
    if !samples.clone().any(|(rows,_)|rows.len()>=2) { return Err("no switch alternatives".into()); }
    Ok(fit_softmax(samples,WIDTH))
}

fn evaluate(split:&str, games:&[Game], model:&Row, path:&Path) -> Result<bool> {
    let mut rows=BufWriter::new(fs::File::create_new(path.join(format!("{split}.tsv")))?);
    writeln!(rows,"draw\tseat\trequest\toptions\ttarget\tprobabilities")?;
    let (mut total,mut missed,mut alone)=(0,0,0);
    let mut deltas=Vec::new();
    let (mut base,mut score,mut log_base,mut log_score)=(0.,0.,0.,0.);
    let mut calibration=[(0usize,0usize,0f64);10];
    for game in games {
        let mut difference=0.;
        let mut choices=0;
        for s in &game.switches {
            total+=1;
            let n=s.rows.len();
            let p=distribution(model,&s.rows);
            let probabilities=p.iter().map(f64::to_string).collect::<Vec<_>>().join(",");
            let label=s.target.map_or_else(||"-".to_string(),|i|i.to_string());
            writeln!(rows,"{}\t{:?}\t{}\t{n}\t{label}\t{probabilities}",game.seed,s.me,s.request)?;
            let Some(index)=s.target else { missed+=1; continue; };
            if n<2 { alone+=1; continue; }
            let uniform=1.-1./n as f64;
            let loss=p.iter().enumerate().map(|(i,&q)|(q-f64::from(i==index)).powi(2)).sum::<f64>();
            base+=uniform;
            score+=loss;
            log_base+=(n as f64).ln();
            log_score-=p[index].ln();
            difference+=(uniform-loss)/2.;
            choices+=1;
            for (i,q) in p.into_iter().enumerate() {
                let bin=&mut calibration[((q*10.) as usize).min(9)];
                bin.0+=1;
                bin.1+=usize::from(i==index);
                bin.2+=q;
            }
        }
        deltas.push(difference/f64::from(choices.max(1)));
    }
    rows.flush()?;
    let n=(total-missed-alone) as f64;
    if n==0. || !log_score.is_finite() { return Err("no finite multi-target scores".into()); }
    let (mean,se)=estimate(&deltas);
    let lower=lower_at(&deltas,400.);
    println!("{split} games={} switches={total} missed={missed} single={alone} compared={n} uniform={:.8} brier={:.8} uniform_log={:.8} log={:.8} gain={:.8} se={:.8} lower={:.8}",
             games.len(),base/n,score/n,log_base/n,log_score/n,2.*mean,2.*se,2.*lower);
    for (i,(count,hits,sum)) in calibration.into_iter().enumerate().filter(|(_,c)|c.0>0) {
        println!("{split} bin={i} options={count} expected={sum:.5} observed={hits}");
    }
    Ok(20*missed<=total && lower>0. && log_score<log_base)
}

pub(in crate::distill) fn run(train:&Path, test:&Path, dir:&Path) -> Result<()> {
    let (games,source)=read("train",train)?;
    let model=fit_weights(&games)?;
    let mut file=fs::File::create_new(dir.join("model.txt"))?;
    writeln!(file,"switch-target-1 {source}")?;
    writeln!(file,"{}",model.iter().map(f64::to_string).collect::<Vec<_>>().join(" "))?;
    file.sync_all()?;
    let fit=evaluate("train",&games,&model,dir)?;
    let (held,digest)=read("test",test)?;
    let ok=evaluate("test",&held,&model,dir)?;
    println!("training={source} diagnostic={digest} eligible={}",fit && ok);
    Ok(())
}

#[test]
fn type_scores_respect_dual_immunities_and_resistances() {
    use pikapro::data::Type::{Electric,Fire,Flying,Grass,Ground,Ice,Water};
    assert_eq!(pressure(TypeSet::dual(Electric,Water),TypeSet::dual(Ground,Flying)),[1.,-3.]);
    assert_eq!(pressure(TypeSet::mono(Fire),TypeSet::dual(Grass,Ice)),[2.,2.]);
    assert_eq!(pressure(TypeSet::mono(Fire),TypeSet::mono(Water)),[-1.,-1.]);
}

#[test]
fn require_a_unique_target_and_train_only_on_alternatives() {
    let menu=Menu {names:vec!["M".into(),"S".into(),"M".into()],rows:vec![[0.;WIDTH];3]};
    assert_eq!(menu.target("M"),None);
    assert_eq!(menu.target("U"),None);
    assert_eq!(menu.target("S"),Some(1));
    let game=|n| Game {seed:0,switches:vec![Observation {me:SideId::P1,request:1,
        rows:vec![[0.;WIDTH];n],target:Some(0)}]};
    assert!(fit_weights(&[game(1)]).is_err());
    let mut training=game(2);
    training.switches[0].rows[0][0]=1.;
    assert!(fit_weights(&[training]).unwrap()[0]>0.);
}
