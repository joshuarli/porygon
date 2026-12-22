use super::{DRAWS, FULL, Forecast, LegalActions, MctsResult, PlayerView, Projection, Reply,
            Result, Row, Side, WIDTH, WORK, distribution, fit_softmax, live, preliminary, projected, report};
use super::super::{Fnv1a, SideId, Teams, fit, generation, hex};
use crate::intervention::{dot, estimate, lower_at};
use std::{fs, io::{BufWriter,Write}, path::Path};

struct Local {
    action: Reply,
    visits: u32,
    margin: f64,
}

fn observe(side: &Side, result: &MctsResult) -> Option<Vec<Local>> {
    let mean = result.s2.iter().map(|x|f64::from(x.total_score)).sum::<f64>()/f64::from(WORK);
    result.s2.iter().map(|x| Some(Local { action:projected(side,x.move_choice)?,
        visits:x.visits, margin:f64::from(x.average_score())-mean })).collect()
}

fn arrange(scores: &[f64], slots: usize) -> Option<Vec<bool>> {
    if slots>scores.len() || scores.iter().any(|x|!x.is_finite()) { return None; }
    let mut order: Vec<_> = (0..scores.len()).collect();
    order.sort_by(|&a,&b|scores[b].total_cmp(&scores[a]));
    let mut keep = vec![false;scores.len()];
    for &i in &order[..slots] { keep[i] = true; }
    Some(keep)
}

struct Menu {
    leaders: Vec<usize>,
    remaining: Vec<usize>,
    features: Vec<Row>,
    previous: Vec<bool>,
    slots: usize,
}

impl Menu {
    fn new(pool: &Forecast, world: &[Local], original: &[f64]) -> Option<Self> {
        let mut ids = Vec::new();
        let mut masses = Vec::new();
        let mut visits = Vec::new();
        for entry in world {
            let index = pool.actions.binary_search(&entry.action).ok()?;
            if ids.contains(&index) || !entry.margin.is_finite() { return None; }
            ids.push(index);
            masses.push(original.get(index)?/pool.rows.get(index)?[2]);
            visits.push(entry.visits);
        }
        let best = *visits.iter().max()?;
        let keep = live::inclusion(&masses,&visits)?;
        let mut menu = Self { leaders:Vec::new(),remaining:Vec::new(),features:Vec::new(),
            previous:Vec::new(),slots:0 };
        let mut order: Vec<_> = (0..ids.len()).collect();
        order.sort_by_key(|&j|ids[j]);
        for j in order {
            let id = ids[j];
            if visits[j]==best {
                if !keep[j] { return None; }
                menu.leaders.push(id);
            } else {
                let mass = f64::from(visits[j])/f64::from(WORK);
                let mut row = pool.rows[id];
                row[FULL..].copy_from_slice(&[mass,mass.sqrt(),mass.max(0.0001).ln()/4.,0.,world[j].margin]);
                menu.features.push(row);
                menu.remaining.push(id);
                menu.previous.push(keep[j]);
                menu.slots+=usize::from(keep[j]);
            }
        }
        Some(menu)
    }

    fn choices(&self, keep: &[bool]) -> Option<Vec<usize>> {
        if keep.len()!=self.remaining.len() { return None; }
        let mut chosen = self.leaders.clone();
        chosen.extend(self.remaining.iter().zip(keep).filter_map(|(&id,&ok)|ok.then_some(id)));
        (chosen.len()==self.leaders.len()+self.slots).then_some(chosen)
    }

    fn fitted(&self, weights: &Row) -> Option<Vec<usize>> {
        let scores: Vec<_> = self.features.iter().map(|row|dot(row,weights)).collect();
        self.choices(&arrange(&scores,self.slots)?)
    }
}

struct Menus {
    pool: Forecast,
    worlds: Vec<Menu>,
    refit: Vec<f64>,
}

fn predict(engine: &Projection, weights: &[Row;2], v: &PlayerView<'_>, legal: &LegalActions,
           key: u64) -> Result<Option<Menus>> {
    let mut samples = Vec::with_capacity(DRAWS);
    let Some(pool) = preliminary(engine,v,legal,key,|state,result,_,_| {
        samples.push(observe(&state.side_two,result));
        Some(())
    }) else { return Ok(None); };
    let original = distribution(&weights[0],&pool.rows);
    let refit = distribution(&weights[1],&pool.rows);
    let worlds = samples.iter().map(|sample|
        Menu::new(&pool,sample.as_ref()?,&original)).collect::<Option<Vec<_>>>().ok_or("invalid projected menu")?;
    if worlds.len()!=DRAWS { return Err("incomplete forecast".into()); }
    Ok(Some(Menus {pool,worlds,refit}))
}

struct Example {
    menu: Menu,
    target: Option<usize>,
    pooled: Vec<usize>,
}

impl Example {
    fn training(&self) -> Option<(&[Row],usize)> {
        if self.menu.slots==0 || self.menu.slots==self.menu.remaining.len() { return None; }
        let target = self.menu.remaining.binary_search(&self.target?).ok()?;
        Some((&self.menu.features,target))
    }

    fn hits(&self, w: &Row) -> Option<[usize;3]> {
        let original = self.menu.choices(&self.menu.previous)?;
        let local = self.menu.fitted(w)?;
        let hit = |ids: &[usize]| usize::from(self.target.is_some_and(|j|ids.contains(&j)));
        Some([hit(&original),hit(&self.pooled),hit(&local)])
    }
}

struct Game {
    seed: u64,
    attempts: usize,
    examples: Vec<Example>,
}

impl Game {
    fn include(&mut self, menus: Menus, played: Reply, hash: &mut Fnv1a) -> Result<()> {
        let target = menus.pool.actions.binary_search(&played).ok();
        hash.write(format!("{played:?}{:?}",menus.pool.actions).as_bytes());
        for menu in menus.worlds {
            let masses: Vec<_> = menu.remaining.iter().map(|&j|menus.refit[j]/menus.pool.rows[j][2]).collect();
            let mask = arrange(&masses,menu.slots).ok_or("invalid pooled ranking")?;
            let pooled = menu.choices(&mask).ok_or("pooled capacity changed")?;
            hash.write(format!("{:?}{:?}{:?}{pooled:?}",menu.leaders,menu.remaining,menu.previous).as_bytes());
            for v in menu.features.iter().flatten() { hash.write(&v.to_le_bytes()); }
            self.examples.push(Example {menu,target,pooled});
        }
        Ok(())
    }
}

struct Split {
    games: Vec<Game>,
    digest: String,
}

fn collect(path: &Path, name: &str) -> Result<Split> {
    let source = Teams::gen9ou_sets()?;
    let engine = generation::parent()?;
    let weights = [live::frozen().ok_or("invalid original fit")?,live::refitted().ok_or("invalid pooled refit")?];
    let mut games = Vec::new();
    let mut hash = Fnv1a::new();
    hash.write(include_bytes!("capacity.rs"));
    let identity = fit::read(&source,&generation::corpus()?,path,generation::seeds(name)?,
        fit::Purpose::Generation(None),|seed,report| {
            let tape = report.tape.ok_or("missing fitted self-play tape")?;
            let mut game = Game {seed, attempts:0, examples:Vec::new()};
            for me in SideId::BOTH {
                let (attempts,labeled) = report::observations(&source,&tape,me,
                    |v,legal,key| predict(&engine,&weights,v,legal,key))?;
                game.attempts+=attempts;
                for (request,menus,played) in labeled {
                    hash.write(&[me.index() as u8]);
                    hash.write(&request.to_le_bytes());
                    game.include(menus,played,&mut hash)?;
                }
            }
            games.push(game);
            if games.len().is_multiple_of(128) { eprintln!("collected {name} through {seed}"); }
            Ok(())
        })?;
    hash.write(&identity.digest());
    Ok(Split {games,digest:hex(&hash.digest())})
}

#[derive(Default)]
struct Counts {
    attempts: usize,
    worlds: usize,
    offered: usize,
    kept: usize,
    represented: usize,
    training: usize,
    hits: [usize;3],
}

impl Counts {
    fn add(&mut self, other: &Self) {
        self.attempts+=other.attempts;
        self.worlds+=other.worlds;
        self.offered+=other.offered;
        self.kept+=other.kept;
        self.represented+=other.represented;
        self.training+=other.training;
        for (n,value) in self.hits.iter_mut().zip(other.hits) { *n+=value; }
    }

    fn measure(game: &Game, weights: &Row) -> Result<Self> {
        let mut counts = Self { attempts:game.attempts, worlds:game.examples.len(),..Self::default() };
        for sample in &game.examples {
            let menu = &sample.menu;
            counts.offered+=menu.leaders.len()+menu.remaining.len();
            counts.kept+=menu.leaders.len()+menu.slots;
            counts.represented+=usize::from(sample.target.is_some_and(|j|
                menu.leaders.contains(&j) || menu.remaining.contains(&j)));
            counts.training+=usize::from(sample.training().is_some());
            let hits = sample.hits(weights).ok_or("ranked capacity changed")?;
            for (n,hit) in counts.hits.iter_mut().zip(hits) { *n+=hit; }
        }
        Ok(counts)
    }

    fn scores(&self) -> [f64;3] {
        self.hits.map(|n| n as f64/(DRAWS*self.attempts.max(1)) as f64)
    }

    fn coverage(&self) -> bool {
        self.attempts>0 && 10*self.worlds>=9*DRAWS*self.attempts
    }
}

fn score(split: &Split, label: &str, w: &Row, dir: &Path, out: &mut fs::File) -> Result<(bool,Vec<[f64;3]>)> {
    let mut table = BufWriter::new(fs::File::create_new(dir.join(format!("{label}.tsv")))?);
    writeln!(table,"seed\tattempts\tworlds\toffered\tkept\trepresented\teligible\toriginal\tpooled\tlocal")?;
    let mut total = Counts::default();
    let mut scores = Vec::new();
    for game in &split.games {
        let c = Counts::measure(game,w)?;
        writeln!(table,"{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",game.seed,c.attempts,c.worlds,
            c.offered,c.kept,c.represented,c.training,c.hits[0],c.hits[1],c.hits[2])?;
        total.add(&c);
        scores.push(c.scores());
    }
    table.flush()?;
    let means = [0,1,2].map(|i| scores.iter().map(|x|x[i]).sum::<f64>()/scores.len() as f64);
    writeln!(out,"{label} games={} attempts={} worlds={} offered={} kept={} represented={} eligible={} hits={:?} coverage={} means={means:?} digest={}",
        scores.len(),total.attempts,total.worlds,total.offered,total.kept,total.represented,total.training,
        total.hits,total.coverage(),split.digest)?;
    Ok((total.coverage(),scores))
}

pub(in crate::distill) fn run(train: &Path, test: &Path, dir: &Path) -> Result<()> {
    let training = collect(train,"train")?;
    let examples = training.games.iter().flat_map(|g|g.examples.iter().filter_map(Example::training));
    if examples.clone().next().is_none() { return Err("no conditional training labels".into()); }
    let model = fit_softmax(examples,WIDTH);
    if model.iter().any(|w|!w.is_finite()) { return Err("nonfinite fit".into()); }
    let mut out = fs::File::create_new(dir.join("model.txt"))?;
    writeln!(out,"reply-capacity-1 {}",training.digest)?;
    for w in model { writeln!(out,"{w}")?; }
    let mut summary = fs::File::create_new(dir.join("comparison.txt"))?;
    let (train_ok,_) = score(&training,"train",&model,dir,&mut summary)?;
    drop(training);
    let diagnostic = collect(test,"test")?;
    let (test_ok,scores) = score(&diagnostic,"test",&model,dir,&mut summary)?;
    let mut proceed = train_ok && test_ok;
    for (i,label) in ["original","pooled"].into_iter().enumerate() {
        let gains: Vec<_> = scores.iter().map(|x|x[2]-x[i]).collect();
        let (mean,se) = estimate(&gains);
        let lower = lower_at(&gains,400.);
        writeln!(summary,"vs={label} mean={mean:.8} se={se:.8} lower={lower:.8}")?;
        proceed &= lower>0.;
    }
    writeln!(summary,"proceed={proceed}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Forecast,Vec<Local>) {
        let actions: Vec<_> = ["A","B","C","D"].map(|s| Reply::Move(s.into(),false)).into();
        let rows = vec![[1.;WIDTH];4];
        let world = [(3,200),(2,100),(0,350),(1,350)].into_iter().map(|(i,visits)|
            Local { action:actions[i].clone(),visits,margin:0. }).collect();
        (Forecast {actions,rows},world)
    }

    #[test]
    fn every_leader_is_kept_at_exact_capacity_with_key_order_ties() {
        let (pool,mut world) = fixture();
        for _ in 0..4 {
            let menu = Menu::new(&pool,&world,&[0.03,0.04,0.07,0.86]).unwrap();
            assert_eq!(menu.choices(&menu.previous).unwrap(),[0,1,3]);
            assert_eq!(menu.fitted(&[0.;WIDTH]).unwrap(),[0,1,2]);
            let mut w = [0.;WIDTH];
            w[FULL] = 1.;
            assert_eq!(menu.fitted(&w).unwrap(),[0,1,3]);
            assert!(menu.choices(&[false,false]).is_none());
            assert!(menu.choices(&[true,true]).is_none());
            world.rotate_left(1);
        }
        assert!(arrange(&[1.,f64::NAN],1).is_none());
        assert!(arrange(&[1.],2).is_none());
        world[0].action=world[1].action.clone();
        assert!(Menu::new(&pool,&world,&[0.25;4]).is_none());
    }

    #[test]
    fn learn_only_when_the_recorded_reply_can_affect_a_ranking() {
        let (pool,world) = fixture();
        let menu = Menu::new(&pool,&world,&[0.03,0.04,0.07,0.86]).unwrap();
        let mut row = Example { menu, target:None, pooled:vec![0,1,3] };
        assert!(row.training().is_none());
        assert_eq!(row.hits(&[0.;WIDTH]),Some([0,0,0]));
        row.target=Some(1);
        assert!(row.training().is_none());
        assert_eq!(row.hits(&[0.;WIDTH]),Some([1,1,1]));
        row.target=Some(2);
        assert_eq!(row.training().unwrap().1,0);
        assert_eq!(row.hits(&[0.;WIDTH]),Some([0,0,1]));
        row.menu.slots=0;
        assert!(row.training().is_none());
        row.menu.slots=2;
        assert!(row.training().is_none());
    }

    #[test]
    fn missing_forecasts_count_against_all_three_scores() {
        let mut count = Counts::default();
        assert_eq!(count.scores(),[0.;3]);
        assert!(!count.coverage());
        count.attempts=10;
        count.worlds=45;
        count.hits=[45,35,40];
        assert!(count.coverage());
        assert_eq!(count.scores(),[0.9,0.7,0.8]);
        count.worlds-=5;
        assert!(!count.coverage());
    }
}
