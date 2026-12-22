use super::{Example, FULL, Projection, Request, Result, Row, WIDTH, distribution, interrupt, learn, live, predict, recorded};
use super::super::{Manifest, Shard, SideId, TEACHER, TEST, TRAIN, Teams, continuations, fit, generation, hex, value};
use crate::{intervention::{estimate, lower_at}, reanalysis::{V10, games}};
use porygon::contract::{Fnv1a, splitmix64};
use std::{collections::BTreeMap, fs, io::Write, ops::Range, path::Path};

struct Group {
    seed: u64,
    attempts: usize,
    examples: Range<usize>,
}

struct Corpus {
    groups: Vec<Group>,
    examples: Vec<Example>,
    hash: Fnv1a,
}

impl Default for Corpus {
    fn default() -> Self {
        Self { groups: Vec::new(), examples: Vec::new(), hash: Fnv1a::new() }
    }
}

pub(super) fn observations<T>(source: &Teams, tape: &Shard, me: SideId,
    mut forecast: impl FnMut(&super::PlayerView<'_>,&super::LegalActions,u64) -> Result<Option<T>>)
    -> Result<(usize,Vec<(u32,T,super::Reply)>)> {
    let seed = tape.match_seed;
    let mut attempts = 0;
    let teams = continuations::matchup(source,seed)?;
    let mut predictions = BTreeMap::new();
    continuations::replay(teams.clone(),tape,me,|request,v,shown,_,_| {
        if shown.request()!=Request::Move || v.turn()%4!=1 || shown.slot(0).len()<2 { return Ok(()); }
        attempts += 1;
        let key = splitmix64(seed) ^ u64::from(request).rotate_left(32) ^ me.index() as u64;
        if let Some(menu) = forecast(v,shown,key)? && predictions.insert(request,menu).is_some() {
            return Err("duplicate request".into());
        }
        Ok(())
    })?;
    let mut labeled = Vec::with_capacity(predictions.len());
    continuations::replay(teams,tape,me.foe(),|request,v,shown,_,played| {
        if let Some(menu) = predictions.remove(&request) {
            if shown.request()!=Request::Move { return Err("expected simultaneous move".into()); }
            let label = recorded(v,played.ok_or("missing reply")?).ok_or("invalid reply")?;
            labeled.push((request,menu,label));
        }
        Ok(())
    })?;
    if !predictions.is_empty() { return Err("unmatched requests".into()); }
    Ok((attempts,labeled))
}

impl Corpus {
    fn game(&mut self, engine: &Projection, source: &Teams, tape: &Shard, me: SideId) -> Result<()> {
        let seed = tape.match_seed;
        let start = self.examples.len();
        let (attempts,labeled) = observations(source,tape,me,|v,shown,key| Ok(predict(engine,v,shown,key)))?;
        self.hash.write(&tape.encode());
        self.hash.write(&[me.index() as u8]);
        for (request,forecast,label) in labeled {
            self.hash.write(&request.to_le_bytes());
            self.hash.write(format!("{label:?}{:?}",forecast.actions).as_bytes());
            for x in forecast.rows.iter().flatten() { self.hash.write(&x.to_le_bytes()); }
            self.examples.push(Example::label(forecast,&label));
        }
        if let Some(group) = self.groups.last_mut().filter(|g| g.seed==seed) {
            group.attempts += attempts;
            group.examples.end = self.examples.len();
        } else {
            self.groups.push(Group { seed, attempts, examples: start..self.examples.len() });
        }
        Ok(())
    }

    fn collect(engine: &Projection, source: &Teams, path: &Path, seeds: Range<u64>,
               manifest: &Manifest, purpose: fit::Purpose<'_>) -> Result<Self> {
        let mut corpus = Corpus::default();
        let id = fit::read(source,manifest,path,seeds,purpose,|seed,report| {
            let tape = report.tape.ok_or("missing self-play game")?;
            for me in SideId::BOTH { corpus.game(engine,source,&tape,me)?; }
            if (seed+1).is_multiple_of(128) { eprintln!("replayed through {seed}"); }
            Ok(())
        })?;
        corpus.hash.write(&id.digest());
        Ok(corpus)
    }

    fn score<const N: usize>(&self, summary: &mut fs::File, dir: &Path, label: &str, labels: [&str;N],
                             scores: impl Fn(&Example) -> [[f64;3];N]) -> Result<(bool, Vec<[f64;N]>)> {
        let mut out = fs::File::create_new(dir.join(format!("{label}.tsv")))?;
        write!(out,"seed\tattempts\tscored\tmissing")?;
        for arm in labels { write!(out,"\t{arm}_loss\t{arm}_mass\t{arm}_top")?; }
        writeln!(out)?;
        let mut sums = [[0.;3];N];
        let mut losses = Vec::with_capacity(self.groups.len());
        let mut unsupported = 0;
        let mut absent = 0;
        for group in &self.groups {
            let data = &self.examples[group.examples.clone()];
            let missing = data.iter().filter(|x| x.target.is_none()).count();
            absent += missing;
            let mut values = [[0.;3];N];
            for example in data {
                for (row,scores) in values.iter_mut().zip(scores(example)) {
                    for (a,x) in row.iter_mut().zip(scores) { *a += x/data.len() as f64; }
                }
            }
            write!(out,"{}\t{}\t{}\t{missing}",group.seed,group.attempts,data.len())?;
            if data.is_empty() { unsupported += 1; }
            for (total,row) in sums.iter_mut().zip(values) {
                for (sum,value) in total.iter_mut().zip(row) {
                    *sum += value;
                    if data.is_empty() { write!(out,"\t-")?; } else { write!(out,"\t{value}")?; }
                }
            }
            writeln!(out)?;
            losses.push(values.map(|row| row[0]));
        }
        let n = self.groups.len();
        let attempts: usize = self.groups.iter().map(|g| g.attempts).sum();
        let count = self.examples.len();
        if count==0 { return Err("no reply forecasts".into()); }
        let id = hex(&self.hash.digest());
        writeln!(summary,"{label} groups={n} unsupported={unsupported} attempts={attempts} scored={count} missing={absent} digest={id}")?;
        for (name,row) in labels.into_iter().zip(sums) {
            let [loss,mass,top] = row.map(|x| x/(n-unsupported) as f64);
            writeln!(summary,"{name} loss={loss:.8} mass={mass:.8} top={top:.8}")?;
        }
        Ok((count*10>=attempts*9 && unsupported*50<=n, losses))
    }

    fn summarize(&self, summary: &mut fs::File, dir: &Path, label: &str, weights: &[Row;2]) -> Result<bool> {
        let (mut pass,losses) = self.score(summary,dir,label,["full","public","calibrated","both"],|x| x.scores(weights))?;
        if label!="train" {
            for (name,i) in [("full",0),("calibrated",2)] {
                let samples = losses.iter().map(|v| (v[i]-v[3])/2.).collect::<Vec<_>>();
                let (gain,se) = estimate(&samples);
                let lower = 2.*lower_at(&samples,80.);
                pass &= lower>0.;
                writeln!(summary,"vs {name} gain={:.8} se={:.8} lower={lower:.8}",gain*2.,se*2.)?;
            }
        }
        Ok(pass)
    }
}

fn compare(train: &Path, test: &Path, dir: &Path) -> Result<()> {
    let source = Teams::gen9ou_sets()?;
    let mut seen = fit::distinct(&source)?;
    for seed in V10.windows.into_iter().flat_map(|w| w..w+V10.pairs) {
        for team in continuations::matchup(&source,seed)? {
            if !seen.insert(fit::roster(&team)) { return Err(format!("repeated v10 roster {seed}").into()); }
        }
    }
    eprintln!("distinct including v10 {}",seen.len());
    let engine = Projection::new(TEACHER)?;
    let mut summary = fs::File::create_new(dir.join("comparison.txt"))?;
    let manifest = value::corpus()?;
    let development = Corpus::collect(&engine,&source,train,TRAIN,&manifest,fit::Purpose::Recover)?;
    let weights = [learn(&development.examples,FULL),learn(&development.examples,WIDTH)];
    let mut model = fs::File::create_new(dir.join("model.txt"))?;
    writeln!(model,"visits-replies-1 {}",hex(&development.hash.digest()))?;
    for (a,b) in weights[0].into_iter().zip(weights[1]) { writeln!(model,"{a} {b}")?; }
    let mut pass = development.summarize(&mut summary,dir,"train",&weights)?;
    drop(development);
    let validation = Corpus::collect(&engine,&source,test,TEST,&manifest,fit::Purpose::Recover)?;
    pass &= validation.summarize(&mut summary,dir,"test",&weights)?;
    let mut external = Corpus::default();
    for (me,tape) in games(&V10,0..u64::MAX)? {
        interrupt::checkpoint();
        external.game(&engine,&source,&tape,me)?;
    }
    if external.groups.len()!=2*V10.pairs as usize { return Err("missing v10 pairs".into()); }
    pass &= external.summarize(&mut summary,dir,"v10",&weights)?;
    writeln!(summary,"passed={pass}")?;
    Ok(())
}

pub(in crate::distill) fn run(train: &Path, test: &Path, dir: &Path) -> Result<()> {
    fit::publish(dir,|staging| compare(train,test,staging))
}

pub(in crate::distill) fn refit(train: &Path, test: &Path, dir: &Path) -> Result<()> {
    let source = Teams::gen9ou_sets()?;
    let manifest = generation::corpus()?;
    let engine = generation::parent()?;
    let split = |name,path| Corpus::collect(&engine,&source,path,generation::seeds(name)?,&manifest,fit::Purpose::Generation(None));
    let data = split("train",train)?;
    let frozen = live::frozen().ok_or("invalid frozen reply model")?;
    let base = learn(&data.examples,FULL);
    let expanded = learn(&data.examples,WIDTH);
    let mut model = fs::File::create_new(dir.join("model.txt"))?;
    writeln!(model,"reply-forecast-1 {}",hex(&data.hash.digest()))?;
    for (a,b) in base.into_iter().zip(expanded) { writeln!(model,"{a} {b}")?; }
    let mut summary = fs::File::create_new(dir.join("comparison.txt"))?;
    let mut score = |label,corpus: &Corpus| -> Result<_> {
        let (pass,losses) = corpus.score(&mut summary,dir,label,["frozen","refit","expanded"],|x| {
            [&frozen,&base,&expanded].map(|w| x.metrics(&distribution(w,&x.forecast.rows)))
        })?;
        if label=="test" { generation::contrasts(&mut summary,&losses,2.)?; }
        Ok(pass)
    };
    let train_coverage = score("train",&data)?;
    drop(data);
    let test_coverage = score("test",&split("test",test)?)?;
    writeln!(summary,"coverage_passed={}",train_coverage && test_coverage)?;
    Ok(())
}
