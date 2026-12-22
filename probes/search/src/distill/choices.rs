use super::{Choice,LegalActions,Request,Result,Teams,fit,generation,hex,replies::fit_softmax};
use crate::{SlotAction,intervention::{estimate,lower_at},posterior::distribution};
use std::{fs,io::{BufWriter,Write},path::Path};

const DRAWS: usize = 5;
const WIDTH: usize = 8;
type Row = [f64;WIDTH];

pub(super) fn features(menu: &[SlotAction], counts: &[Vec<u32>]) -> Option<Vec<Row>> {
    if menu.len()<2 || counts.len()!=DRAWS || counts.iter().any(|v|v.len()!=menu.len() ||
        v.iter().map(|&n|u64::from(n)).sum::<u64>()!=1000) { return None; }
    let best: Vec<_> = counts.iter().map(|v| *v.iter().max().unwrap()).collect();
    Some(menu.iter().enumerate().map(|(i,action)| {
        let total = counts.iter().map(|v|v[i]).sum::<u32>();
        let mean = f64::from(total)/5000.;
        let mut min = 1.0f64;
        let mut max = 0.0f64;
        let mut sum = 0.;
        let mut leaders = 0;
        for (v,top) in counts.iter().zip(&best) {
            let p = f64::from(v[i])/1000.;
            min = min.min(p);
            max = max.max(p);
            sum += (p-mean).powi(2);
            leaders += u32::from(v[i]==*top);
        }
        [f64::from(total).ln_1p(),mean,min,max,(sum/5.).sqrt(),f64::from(leaders)/5.,
            f64::from(matches!(action,SlotAction::Switch(_))),
            f64::from(matches!(action,SlotAction::Move { gimmick:Some(_), .. }))]
    }).collect())
}

fn cutoff(probabilities: &[f64]) -> Option<f64> {
    let mut sorted = probabilities.to_vec();
    if sorted.iter().any(|p|!p.is_finite() || *p<0.) { return None; }
    sorted.sort_by(|x,y|y.total_cmp(x));
    let mut sum = 0.;
    sorted.into_iter().find(|p| { sum+=p; sum>=0.95 })
}

struct Example {
    rows: Vec<Row>,
    selected: usize,
}

#[derive(Default)]
pub(super) struct Game {
    examples: Vec<Example>,
    other: usize,
    retry: usize,
    forced: usize,
    fallback: usize,
    partial: usize,
}

impl Game {
    pub(super) fn observe(&mut self, legal: &LegalActions, retry: bool, selected: Choice, text: &str) -> Option<()> {
        let menu = legal.slot(0);
        if legal.request()!=Request::Move { self.other+=1; }
        else if retry { self.retry+=1; }
        else if menu.len()<=1 { self.forced+=1; }
        else if text.starts_with('-') { self.fallback+=1; }
        else if text.split(';').count()!=10 { self.partial+=1; }
        else {
            let counts = text.split(';').take(DRAWS).map(|row|
                row.split(',').map(|n|n.parse().ok()).collect::<Option<Vec<_>>>()
            ).collect::<Option<Vec<_>>>()?;
            let rows = features(menu,&counts)?;
            let selected = menu.iter().position(|&a|Choice::single(a)==selected)?;
            self.examples.push(Example { rows,selected });
        }
        Some(())
    }
}

struct Corpus {
    games: Vec<(u64,Game)>,
    digest: String,
}

#[derive(Default)]
struct Score {
    loss: f64,
    accuracy: f64,
    retained: usize,
    kept: usize,
}

impl Score {
    fn add(&mut self, ps: &[f64], choice: usize) -> Result<()> {
        let cut = cutoff(ps).ok_or("invalid choice probabilities")?;
        self.loss += ps.iter().enumerate().map(|(i,p)|(p-f64::from(i==choice)).powi(2)).sum::<f64>();
        if !ps.iter().any(|&p|p>ps[choice]) {
            self.accuracy += 1./ps.iter().filter(|&&p|p==ps[choice]).count() as f64;
        }
        self.retained += usize::from(ps[choice]>=cut);
        self.kept += ps.iter().filter(|&&p|p>=cut).count();
        Ok(())
    }
}

struct Summary {
    losses: Vec<[f64;3]>,
    retention: [bool;3],
    coverage: bool,
}

impl Corpus {
    fn read(path: &Path, name: &str) -> Result<Self> {
        let mut games = Vec::new();
        let id = fit::read(&Teams::gen9ou_sets()?,&generation::corpus()?,path,generation::seeds(name)?,
            fit::Purpose::Choices,|seed,report| {
                if report.meters.iter().any(|m|m.ns==0) { return Err("missing decision CPU".into()); }
                games.push((seed,report.choices));
                Ok(())
            })?;
        Ok(Self { games,digest:hex(&id.digest()) })
    }

    fn score(&self, name: &str, dir: &Path, summary: &mut impl Write, weights: &[Row;2]) -> Result<Summary> {
        let mut file = BufWriter::new(fs::File::create_new(dir.join(format!("{name}.tsv")))?);
        writeln!(file,"seed\tother_request\tretry\tforced\tfallback\tpartial\tused\toptions\traw_loss\ttemperature_loss\tfull_loss\traw_retained\ttemperature_retained\tfull_retained\traw_kept\ttemperature_kept\tfull_kept")?;
        let mut totals: [Score;3] = Default::default();
        let mut losses = Vec::new();
        let mut missing = 0;
        let mut n = 0;
        let mut options = 0;
        let mut excluded = [0;5];
        for (key,g) in &self.games {
            let used = g.examples.len();
            let before = totals.each_ref().map(|s|(s.loss,s.retained,s.kept));
            let mut available = 0;
            for e in &g.examples {
                let raw = e.rows.iter().map(|x|x[1]).collect::<Vec<_>>();
                available+=raw.len();
                totals[0].add(&raw,e.selected)?;
                for (model,w) in totals[1..].iter_mut().zip(weights) {
                    model.add(&distribution(w,&e.rows),e.selected)?;
                }
            }
            let mut row = [0.;3];
            write!(file,"{key}")?;
            for (total,x) in excluded.iter_mut().zip([g.other,g.retry,g.forced,g.fallback,g.partial]) {
                *total+=x;
                write!(file,"\t{x}")?;
            }
            write!(file,"\t{used}\t{available}")?;
            for i in 0..3 {
                row[i] = (totals[i].loss-before[i].0)/used.max(1) as f64;
                write!(file,"\t{:.12}",row[i])?;
            }
            for i in 0..3 { write!(file,"\t{}",totals[i].retained-before[i].1)?; }
            for i in 0..3 { write!(file,"\t{}",totals[i].kept-before[i].2)?; }
            writeln!(file)?;
            losses.push(row);
            n+=used;
            options+=available;
            missing+=usize::from(used==0);
        }
        file.flush()?;
        if n==0 { return Err("no eligible choices".into()); }
        let games = losses.len();
        let coverage = missing*20<=games;
        writeln!(summary,"{name} games={games} missing={missing} coverage={coverage} used={n} options={options} other_retry_forced_fallback_partial={excluded:?} digest={}",self.digest)?;
        for (i,label) in ["raw","temperature","full"].iter().enumerate() {
            let mean = losses.iter().map(|row|row[i]).sum::<f64>()/games as f64;
            let s = &totals[i];
            writeln!(summary,"{label} game_loss={mean:.9} accuracy={:.8} retained={} kept={}",
                s.accuracy/n as f64,s.retained,s.kept)?;
        }
        Ok(Summary { losses,coverage,retention:totals.map(|s|s.retained*20>=n*19) })
    }
}

fn selection(coverage: bool, retention: [bool;3], lower: [f64;3]) -> &'static str {
    if coverage && retention[2] && lower[1]>0. && lower[2]>0. { "full" }
    else if coverage && retention[1] && lower[0]>0. { "temperature" }
    else { "none" }
}

pub(super) fn run(train: &Path, test: &Path, dir: &Path) -> Result<()> {
    let mut out = fs::File::create_new(dir.join("comparison.txt"))?;
    let training = Corpus::read(train,"train")?;
    let examples = training.games.iter().flat_map(|(_,g)| &g.examples)
        .map(|e|(e.rows.as_slice(),e.selected));
    let weights = [fit_softmax(examples.clone(),1),fit_softmax(examples,WIDTH)];
    let mut model = fs::File::create_new(dir.join("model.txt"))?;
    writeln!(model,"parent-choices-1 {}",training.digest)?;
    for j in 0..WIDTH { writeln!(model,"{j} {} {}",weights[0][j],weights[1][j])?; }
    let fit = training.score("train",dir,&mut out,&weights)?;
    drop(training);
    let holdout = Corpus::read(test,"test")?.score("test",dir,&mut out,&weights)?;
    let labels = ["raw","temperature","full"];
    let mut lower = [0.;3];
    for (i,(a,b)) in [(0,1),(0,2),(1,2)].into_iter().enumerate() {
        let deltas = holdout.losses.iter().map(|g|(g[a]-g[b])/2.).collect::<Vec<_>>();
        let (gain,se) = estimate(&deltas);
        lower[i] = 2.*lower_at(&deltas,300.);
        writeln!(out,"{} vs {} gain={:.9} se={:.9} lower={:.9}",labels[b],labels[a],2.*gain,2.*se,lower[i])?;
    }
    let selected = selection(fit.coverage && holdout.coverage,holdout.retention,lower);
    writeln!(out,"selected={selected}")?;
    Ok(())
}

pub(super) const MODEL: &str = include_str!("../../evidence/generation/choices/model.txt");
const HEADER: &str = "parent-choices-1 ed3d783231736edeaf125b79af9e8fe7d81c076a767c71d1fc5fcf637401c1fc";

pub(super) struct Model(Row);

impl Model {
    pub(super) fn decode(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()?!=HEADER { return None; }
        let mut weights = [0.;WIDTH];
        for (i,w) in weights.iter_mut().enumerate() {
            let mut cells = lines.next()?.split(' ');
            if cells.next()?.parse::<usize>().ok()?!=i { return None; }
            let temperature = cells.next()?.parse::<f64>().ok()?;
            *w = cells.next()?.parse::<f64>().ok()?;
            if cells.next().is_some() || !w.is_finite() || !temperature.is_finite() ||
                (i>0 && temperature!=0.) { return None; }
        }
        lines.next().is_none().then_some(Self(weights))
    }

    pub(super) fn probabilities(&self, rows: &[Row]) -> Vec<f64> {
        distribution(&self.0,rows)
    }

    pub(super) fn shortlist(&self, legal: &LegalActions, worlds: &[(crate::State,super::MctsResult)])
            -> Option<Vec<Choice>> {
        let menu = super::menu(legal);
        let histograms = worlds.iter().map(|(_,r)|super::counts(r,legal,&menu)).collect::<Option<Vec<_>>>()?;
        let rows = features(legal.slot(0),&histograms)?;
        let p = self.probabilities(&rows);
        let cut = cutoff(&p)?;
        Some(menu.into_iter().zip(p).filter_map(|(a,mass)|(mass>=cut).then_some(a)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_the_full_column_with_its_training_digest() {
        let m = Model::decode(MODEL).unwrap();
        assert_eq!(m.0[0],5.853838275266283);
        assert_eq!(m.0[7],1.015976191968104);
        assert!(Model::decode(&MODEL.replace(HEADER,"unknown")).is_none());
        assert!(Model::decode(&MODEL.replace("7 0 ","6 0 ")).is_none());
        assert!(Model::decode(&MODEL.replace("1.015976191968104","NaN")).is_none());
        assert!(Model::decode(&format!("{MODEL}8 0 1\n")).is_none());
    }

    #[test]
    fn count_features_are_menu_aligned_and_ignore_sample_order() {
        let menu = [SlotAction::Switch(2),SlotAction::Switch(1),SlotAction::Pass];
        let mut counts = vec![vec![900,100,0],vec![0,1000,0],vec![500,500,0],vec![300,700,0],vec![800,200,0]];
        let rows = features(&menu,&counts).unwrap();
        assert_eq!(rows[0][0],2500f64.ln_1p());
        assert_eq!(&rows[0][1..4],&[0.5,0.,0.9]);
        assert_eq!(&rows[0][5..],&[0.6,1.,0.]);
        assert_eq!(rows[2],[0.;WIDTH]);
        counts.reverse();
        let reversed = features(&menu,&counts).unwrap();
        for (x,y) in rows.iter().flatten().zip(reversed.iter().flatten()) {
            assert!((x-y).abs()<1e-12);
        }
        assert!(features(&menu,&counts[..4]).is_none());
        assert!(features(&menu[..2],&counts).is_none());
        counts[4][0]=901;
        assert!(features(&menu,&counts).is_none());
    }

    #[test]
    fn temperature_can_only_fit_the_first_column() {
        let observations = [[2.,4.,0.,0.,0.,0.,0.,0.],[0.;WIDTH]];
        let w = fit_softmax(std::iter::once((observations.as_slice(),0)),1);
        assert!(w[0]>0.);
        assert_eq!(w[1..],[0.;WIDTH-1]);
        assert!(distribution(&w,&observations)[0]>0.5);
        let full = fit_softmax(std::iter::once((observations.as_slice(),0)),WIDTH);
        assert!(full[1]>0.);
    }

    #[test]
    fn shortlist_keeps_cutoff_ties_and_evaluation_counts_missed_choices() {
        let mut s = Score::default();
        s.add(&[0.94,0.03,0.03],1).unwrap();
        assert_eq!((s.kept,s.retained),(3,1));
        let loss = s.loss;
        s.add(&[1.,0.,0.],1).unwrap();
        assert!((s.loss-loss-2.).abs()<1e-12);
        assert_eq!((s.kept,s.retained),(4,1));
        assert_eq!(cutoff(&[0.,0.]),None);
        assert_eq!(cutoff(&[1.,f64::NAN]),None);
        for (coverage,retention,bounds,choice) in [
            (true,[true;3],[1.,1.,1.],"full"),
            (true,[true;3],[1.,1.,0.],"temperature"),
            (true,[true,true,false],[1.,1.,1.],"temperature"),
            (true,[true;3],[0.,1.,0.],"none"),
            (false,[true;3],[1.,1.,1.],"none"),
        ] {
            assert_eq!(selection(coverage,retention,bounds),choice);
        }
    }
}
