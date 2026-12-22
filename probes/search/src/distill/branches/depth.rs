use super::{Agent, Choice, Data, Features, Fnv1a, LegalActions, Meter, Path, Positions, Result, Root,
    SideId, Study, WIDTH, continuations, fit, fs, generation, hex, interrupt, lines, rng_for, stream};
use super::super::choices;
use crate::{SlotAction,intervention::{Model,dot,estimate,ridge}};
use std::io::{BufRead,BufReader,BufWriter,Write};

pub(in crate::distill) struct Policy {
    choices: choices::Model,
    value: Model<WIDTH>,
    cutoff: f64,
}

impl Policy {
    pub(in crate::distill) fn decode(text: &str, header: &str) -> Option<Self> {
        let mut lines=text.lines();
        if lines.next()?!=header { return None; }
        let (threshold,weights)=lines.next()?.split_once(' ')?;
        let cutoff=threshold.parse::<f64>().ok().filter(|v|v.is_finite())?;
        if lines.next().is_some() { return None; }
        let choices=choices::Model::decode(choices::MODEL)?;
        let value=super::replies::read_linear(weights)?;
        Some(Self {choices,value,cutoff})
    }

    pub(in crate::distill) fn stop(&self, menu: &[SlotAction], counts: &[Vec<u32>]) -> Option<bool> {
        let Pilot {x,..}=pilot(menu,counts,&self.choices)?;
        Some(x[7]>0. && priority(&self.value,&x)<self.cutoff)
    }
}

pub(super) struct Candidate {
    root: Root,
    changed: bool,
}

struct Pilot {
    winner: usize,
    x: Features,
}

fn pilot(menu: &[SlotAction], counts: &[Vec<u32>], model: &choices::Model) -> Option<Pilot> {
    let rows = choices::features(menu,counts)?;
    let p = model.probabilities(&rows);
    let winner = (0..rows.len()).max_by(|&a,&b|rows[a][1].total_cmp(&rows[b][1]))?;
    let other = (0..rows.len()).filter(|&i|i!=winner).max_by(|&a,&b|rows[a][1].total_cmp(&rows[b][1]))?;
    let a = rows[winner];
    let b = rows[other];
    let x = [1.-p[winner],a[1],a[2],a[4],a[5],a[6],a[7],a[1]-b[1],b[5],
        rows.iter().map(|r|r[1]*r[1]).sum(),rows.iter().map(|r|r[1]*r[6]).sum(),
        rows.iter().map(|r|r[1]*r[7]).sum()];
    x.iter().all(|x|x.is_finite()).then_some(Pilot {winner,x})
}

impl Positions {
    pub(in crate::distill) fn early(&mut self, me: SideId, legal: &LegalActions, chosen: usize,
                                   votes: &str, model: &choices::Model) -> Option<()> {
        if votes.split(';').count()!=10 { return Some(()); }
        let counts = votes.split(';').take(5).map(|row|
            row.split(',').map(|s|s.parse().ok()).collect::<Option<Vec<_>>>()
        ).collect::<Option<Vec<_>>>()?;
        let menu = legal.slot(0);
        let Pilot {winner,x} = pilot(menu,&counts,model)?;
        if x[7]>0. {
            let root = Root {index:self.attempts.len().checked_sub(1)?,other:Choice::single(menu[winner]),x};
            self.early[me.index()].push(Candidate {root,changed:winner!=chosen});
        }
        Some(())
    }
}

struct Decision {
    request: u32,
    x: Features,
    changed: bool,
    label: Option<f64>,
}

type Game = [Vec<Decision>;2];

struct Experiment {
    study: Study,
    model: choices::Model,
    cost: Meter,
}

impl Experiment {
    fn new() -> Result<Self> {
        let mut study = Study::new()?;
        let mut hash = Fnv1a::new();
        for input in [study.identity.as_bytes(),include_bytes!("depth.rs"),include_bytes!("../choices.rs"),
                      choices::MODEL.as_bytes()] { hash.write(input); }
        study.identity = hex(&hash.digest());
        let model = choices::Model::decode(choices::MODEL).ok_or("invalid parent predictor")?;
        Ok(Self {study,model,cost:Meter::default()})
    }

    fn game(&mut self, seed: u64, line: &str, data: &mut Data) -> Result<Game> {
        let study = &self.study;
        let teams = continuations::matchup(&study.teams,seed)?;
        let parent = fit::replay(&study.parent,teams,seed,line,fit::Purpose::Depth(&self.model))?;
        if parent.meters.iter().any(|m|m.ns==0) { return Err("missing parent work".into()); }
        let tape = parent.tape.ok_or("missing depth tape")?;
        let id = line.split_once('\t').ok_or("missing parent digest")?.0;
        let mut result = Game::default();
        for me in SideId::BOTH {
            let i = me.index();
            let rows = &parent.roots.early[i];
            let changed: Vec<_> = rows.iter().filter_map(|r|r.changed.then_some(r.root.index)).collect();
            let index = if changed.is_empty() { None }
                else { Some(*rng_for(seed^(1<<52),stream(me)).sample(&changed)) };
            let key = format!("{seed}\t{me:?}\t{}\t{id}\t{}\t{}\t{index:?}",study.identity,rows.len(),changed.len());
            if data.row(&key,||Ok("-".into()))?!="-" { return Err("depth sample drift".into()); }
            for row in rows {
                let root = &row.root;
                let label = if Some(root.index)==index {
                    let [deep,early] = study.paired(&tape,&parent.roots,me,root,id,data,&mut self.cost)?;
                    Some(deep-early)
                } else { None };
                result[i].push(Decision {
                    request:tape.decisions[root.index].request,x:root.x,changed:row.changed,label,
                });
            }
        }
        Ok(result)
    }
}

fn collect(name: &str, index: usize, path: &Path) -> Result<()> {
    let mut trial = Experiment::new()?;
    super::block(name,index,path,|seed,line,data|trial.game(seed,line,data).map(drop))
}

fn verify(name: &str, path: &Path, pairs: &Path) -> Result<Vec<Game>> {
    let mut trial = Experiment::new()?;
    let mut data = Data::Verify(BufReader::new(fs::File::open(pairs)?).lines());
    let mut parents = lines(path)?;
    let mut games = Vec::new();
    for seed in generation::seeds(name)? {
        interrupt::checkpoint();
        let line = parents.next().ok_or("short parent archive")??;
        games.push(trial.game(seed,&line,&mut data)?);
    }
    let Data::Verify(mut rows) = data else { unreachable!() };
    if parents.next().is_some() || rows.next().is_some() { return Err("extra depth rows".into()); }
    println!("{name} source={} parent={} games={}\n{:?}",trial.study.identity,trial.study.engine.name(),games.len(),trial.cost);
    Ok(games)
}

fn priority(judge: &Model<WIDTH>, x: &Features) -> f64 {
    x[0]*(judge.intercept + dot(&judge.slopes,x))
}

fn quartile(mut values: Vec<f64>) -> Result<f64> {
    if values.len()<4 || !values.iter().all(|x|x.is_finite()) { return Err("invalid search priorities".into()); }
    values.sort_unstable_by(f64::total_cmp);
    Ok(values[values.len()/4])
}

fn multiplicity(rows: &[Decision]) -> usize { rows.iter().filter(|r|r.changed).count() }

fn weighted(rows: &[Decision]) -> impl Clone + Iterator<Item=(Features,f64)> + '_ {
    let n=multiplicity(rows);
    rows.iter().filter_map(|r|r.label.map(|y|(r.x,y))).flat_map(move |xy|std::iter::repeat_n(xy,n))
}

fn train(games: &[Game]) -> Result<(Model<WIDTH>,[f64;2])> {
    let judge = ridge(games.iter().flatten().flat_map(|rows|weighted(rows)),1000.)?;
    let rows = games.iter().flatten().flatten();
    let likelihood = quartile(rows.clone().map(|r|r.x[0]).collect())?;
    let utility = quartile(rows.map(|r|priority(&judge,&r.x)).collect())?;
    Ok((judge,[likelihood,utility]))
}

fn report(name: &str, games: &[Game], judge: &Model<WIDTH>, cuts: [f64;2], path: &Path) -> Result<String> {
    let mut log = BufWriter::new(fs::File::create_new(path.join(format!("{name}.tsv")))?);
    write!(log,"seed\tseat\trequest\tchanged\tweight\tfull_minus_stop\tpriority\tstop")?;
    for i in 0..WIDTH { write!(log,"\tx{i}")?; }
    writeln!(log)?;
    let mut digest = Fnv1a::new();
    digest.write(include_bytes!("depth.rs"));
    digest.write(choices::MODEL.as_bytes());
    let mut offers = 0;
    let mut changes = 0;
    let mut better = 0;
    let mut worse = 0;
    let mut pairs = 0;
    let mut stopped = [0;3];
    let mut lost = [0;3];
    let mut samples: [Vec<f64>;3] = std::array::from_fn(|_|Vec::new());
    for (seed,game) in generation::seeds(name)?.zip(games) {
        let mut gain = [0.;3];
        for (side,rows) in SideId::BOTH.into_iter().zip(game) {
            let n = multiplicity(rows);
            offers+=rows.len();
            changes+=n;
            for r in rows {
                let value = priority(judge,&r.x);
                let early = [true,r.x[0]<cuts[0],value<cuts[1]];
                if let Some(y) = r.label {
                    pairs+=1;
                    better+=usize::from(y>0.);
                    worse+=usize::from(y<0.);
                }
                for (i,stop) in early.into_iter().enumerate() {
                    if stop {
                        stopped[i]+=1;
                        lost[i]+=usize::from(r.changed);
                        if let Some(y) = r.label { gain[i]-=0.5*y*n as f64/rows.len() as f64; }
                    }
                }
                let y = r.label.map_or_else(||"-".to_owned(),|y|y.to_string());
                let mut record = format!("{seed}\t{side:?}\t{}\t{}\t{}\t{y}\t{value}\t{}",r.request,r.changed,
                    if r.label.is_some() { n } else { 0 },early[2]);
                for x in r.x { record.push_str(&format!("\t{x}")); }
                writeln!(log,"{record}")?;
                digest.write(record.as_bytes());
                digest.write(b"\n");
            }
        }
        for (sample,y) in samples.iter_mut().zip(gain) { sample.push(y); }
    }
    log.flush()?;
    println!("roots={offers} changes={changes} pairs={pairs} full_better={better} full_worse={worse} thresholds={cuts:?}");
    for (i,label) in ["all","probability","value"].into_iter().enumerate() {
        let (mean,se)=estimate(&samples[i]);
        println!("{label} stopped={} changed={} stop_minus_parent={mean:.8} se={se:.8} lower={:.8}",
            stopped[i],lost[i],crate::intervention::lower_at(&samples[i],600.));
    }
    Ok(hex(&digest.digest()))
}

fn fit(training: &Path, a: &Path, held: &Path, b: &Path, dir: &Path) -> Result<()> {
    fit::publish(dir,|path| {
        let games = verify("train",training,a)?;
        let (judge,cuts) = train(&games)?;
        let source = report("train",&games,&judge,cuts,path)?;
        let mut out = fs::File::create_new(path.join("model.txt"))?;
        writeln!(out,"depth-1 {source}")?;
        write!(out,"{} {}",cuts[1],judge.intercept)?;
        for weight in judge.slopes { write!(out," {weight}")?; }
        writeln!(out)?;
        out.flush()?;
        let test = verify("test",held,b)?;
        println!("diagnostic={}",report("test",&test,&judge,cuts,path)?);
        Ok(())
    })
}

pub(in crate::distill) fn run(args: &[String]) -> Result<()> {
    match args {
        [cmd,name,index,file] if cmd=="collect" => collect(name,index.parse()?,file.as_ref()),
        [cmd,train,a,test,b,out] if cmd=="fit" => fit(train.as_ref(),a.as_ref(),test.as_ref(),b.as_ref(),out.as_ref()),
        _ => Err(super::super::HELP.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ties_and_exactly_the_cutoff_always_continue() {
        let menu=[SlotAction::Switch(0),SlotAction::Switch(1)];
        let row=|cut:&str|format!("test\n{cut} 0{}\n"," 0".repeat(WIDTH));
        let input=vec![vec![800,200];5];
        let model=Policy::decode(&row("1"),"test").unwrap();
        assert_eq!(model.stop(&menu,&input),Some(true));
        assert_eq!(model.stop(&menu,&vec![vec![500,500];5]),Some(false));
        assert_eq!(model.stop(&menu,&input[..4]),None);
        let exact=Policy::decode(&row("0"),"test").unwrap();
        assert_eq!(exact.stop(&menu,&input),Some(false));
        for bad in [row("NaN"),row("inf"),row("0 1"),row("1").replacen(" 0"," NaN",1)] {
            assert!(Policy::decode(&bad,"test").is_none());
        }
    }

    #[test]
    fn stop_only_on_a_unique_pilot_and_price_the_chance_of_a_change() {
        let model = choices::Model::decode(choices::MODEL).unwrap();
        let menu = [SlotAction::Switch(0),SlotAction::Switch(1)];
        let vote = |a|pilot(&menu,&vec![vec![a,1000-a];5],&model).unwrap();
        assert_eq!(vote(500).x[7],0.);
        let p = vote(600);
        assert_eq!(p.winner,0);
        assert!((p.x[7]-0.2).abs()<1e-8);
        let gain = Model {intercept:0.2,slopes:[0.;WIDTH]};
        assert!(priority(&gain,&p.x)>priority(&gain,&vote(950).x));
        assert_eq!(vote(350).winner,1);
        assert!(pilot(&menu,&vec![vec![400,598];5],&model).is_none());
    }

    #[test]
    fn record_only_the_initial_choice_and_keep_unchanged_votes() {
        use crate::Request;
        let model = choices::Model::decode(choices::MODEL).unwrap();
        let mut slots = std::array::from_fn(|_|pikapro::legal::SlotActions::default());
        for i in [1,2] { slots[0].push(SlotAction::Switch(i)); }
        let menu = LegalActions::from_slots(Request::Move,slots,1,6,2);
        let mut roots = Positions::default();
        let me = SideId::P1;
        let action = Choice::single(SlotAction::Switch(2));
        let visits = |pilot|[pilot,"0,2000"].into_iter().flat_map(|x|[x;5]).collect::<Vec<_>>().join(";");
        for (i,row) in ["500,500","550,450","400,600"].into_iter().enumerate() {
            roots.record(me,false,Request::Move,action).unwrap();
            roots.early(me,&menu,1,&visits(row),&model).unwrap();
            assert_eq!(roots.early[0].len(),i);
        }
        roots.early(me,&menu,1,"1,999",&model).unwrap();
        assert_eq!(roots.early[0].len(),2);
        assert!(roots.early[0][0].changed);
        assert_eq!(roots.early[0][0].root.index,1);
        assert_eq!(roots.early[0][0].root.other,Choice::single(SlotAction::Switch(1)));
        assert!(!roots.early[0][1].changed);
        assert_eq!(roots.early[0][1].root.index,2);
        assert!(roots.early[1].is_empty());
    }

    #[test]
    fn each_sample_represents_its_own_seat_disagreements() {
        let row = |changed,label|Decision {request:8,x:[1.;WIDTH],changed,label};
        let rows = [row(true,None),row(false,None),row(true,Some(-0.5)),row(true,None)];
        assert_eq!(weighted(&rows).collect::<Vec<_>>(),vec![([1.;WIDTH],-0.5);3]);
        assert_eq!(weighted(&[row(false,None)]).count(),0);
        assert_eq!(quartile(vec![0.1,0.9,-1.,0.3]).unwrap(),0.1);
        assert!(quartile(vec![f64::NAN;4]).is_err());
    }
}
