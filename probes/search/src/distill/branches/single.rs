use super::{Agent, Choice, Data, Fnv1a, Manifest, Meter, Path, Positions, Request, Result, Shard,
    SideId, Study, continuations, fit, format_choice, fs, generation, hex, interrupt, lines, points};
use super::replies::marginal::{self,EDITS,Features,Judge,Root,WIDTH};
use crate::intervention::{estimate,lower_at,ridge};
use porygon::contract::splitmix64;
use std::{io::{BufRead,BufReader,BufWriter,Write},array};

struct Sample {
    request: u32,
    root: Root,
    scores: [f64;3],
}

impl Sample {
    fn train(&self, i: usize) -> Option<(Features,f64)> {
        Some((self.root.proposals[i].as_ref()?.features,self.delta(i)))
    }

    fn delta(&self, i: usize) -> f64 { self.scores[i+1]-self.scores[0] }
}

type Game = [Vec<Sample>;2];

#[derive(Default)]
struct Work {
    attempted: usize,
    complete: usize,
    changed: usize,
    played: usize,
    probes: u64,
    cost: Meter,
}

fn study() -> Result<Study> {
    let mut study = Study::new()?;
    let mut hash = Fnv1a::new();
    for bytes in [study.identity.as_bytes(),include_bytes!("single.rs"),
                  include_bytes!("../replies/marginal.rs"),include_bytes!("../replies/allocation.rs")] {
        hash.write(bytes);
    }
    study.identity = hex(&hash.digest());
    Ok(study)
}

fn treatments(root: &Root) -> String {
    let mut hash = Fnv1a::new();
    hash.write(&root.iterations.to_le_bytes());
    for (i,p) in root.proposals.iter().enumerate() {
        hash.write(&[i as u8,u8::from(p.is_some())]);
        if let Some(p) = p {
            hash.write(&(p.id as u64).to_le_bytes());
            for x in p.features { hash.write(&x.to_le_bytes()); }
        }
    }
    let [a,b,c] = root.choices.map(|choice|format_choice(&choice,1));
    format!("{}\t{a}\t{b}\t{c}",hex(&hash.digest()))
}

fn outcomes(choices: [Choice;3], rotation: usize,
            mut play: impl FnMut(usize,Choice) -> Result<f64>) -> Result<[f64;3]> {
    let mut scores = [0.;3];
    if choices.iter().all(|c| *c==choices[0]) { return Ok(scores); }
    for j in 0..3 {
        let i=(rotation+j)%3;
        if choices[..i].contains(&choices[i]) { continue; }
        let y=play(i,choices[i])?;
        for k in i..3 {
            if choices[k]==choices[i] { scores[k]=y; }
        }
    }
    Ok(scores)
}

struct Parent<'a> {
    study: &'a Study,
    id: &'a str,
    tape: &'a Shard,
    roots: &'a Positions,
}

impl Parent<'_> {
    fn observe(&self, side: SideId, data: &mut Data, work: &mut Work) -> Result<Vec<Sample>> {
        let seed = self.tape.match_seed;
        let i = side.index();
        let mut roots = Vec::new();
        let mut done = false;
        let mut attempted = 0;
        let mut selected = self.roots.candidates[i].iter().copied().peekable();
        let teams = continuations::matchup(&self.study.teams,seed)?;
        continuations::replay(teams,self.tape,side,|request,v,legal,_,action| {
            if done { return Ok(()); }
            let Some(&index) = selected.peek() else { return Ok(()); };
            if self.tape.decisions[index].request!=request { return Ok(()); }
            selected.next();
            if action.is_none() || v.own.updated || legal.request()!=Request::Move {
                return Err("missing initial move for reply intervention".into());
            }
            attempted+=1;
            work.attempted+=1;
            let key = splitmix64(seed^(1<<53)) ^ u64::from(request).rotate_left(32) ^ i as u64;
            let prefix = format!("{seed}\t{side:?}\t{request}");
            let Some(root) = marginal::probe(&self.study.engine,v,legal,key) else {
                if data.row(&prefix,||Ok("unavailable".into()))?!="unavailable" {
                    return Err("reply availability drift".into());
                }
                return Ok(());
            };
            work.complete+=1;
            work.probes+=root.iterations;
            let tag = treatments(&root);
            if data.row(&prefix,||Ok(tag.clone()))?!=tag { return Err("reply intervention drift".into()); }
            let scores = outcomes(root.choices,(seed as usize+i)%3,|arm,action| {
                let forced = self.roots.intervene(self.tape,side,index,Some(action))?;
                let name = format!("reply-marginal-1-{}-{}-{side:?}-{request}-{arm}-{tag}",
                    self.study.identity,self.id);
                let manifest = Manifest::gen9ou("pikapro-teams:sets",&name);
                let key = format!("{prefix}\tplay\t{arm}");
                let text = data.row(&key,||self.study.play(seed,side,&forced,&manifest))?;
                let replay = fit::replay(&manifest,continuations::matchup(&self.study.teams,seed)?,seed,
                                          &text,fit::Purpose::Continuation(&forced))?;
                work.played+=1;
                for m in replay.meters { work.cost.add(&m); }
                points(side,replay.outcome)
            })?;
            done = root.choices.iter().any(|&c|c!=root.choices[0]);
            work.changed+=usize::from(done);
            roots.push(Sample {request,root,scores});
            Ok(())
        })?;
        if !done && selected.next().is_some() { return Err("unvisited reply intervention".into()); }
        let key = format!("{seed}\t{side:?}\tend\t{}\t{}\t{}",self.study.identity,self.id,attempted);
        if data.row(&key,||Ok("-".into()))?!="-" { return Err("unexpected reply intervention".into()); }
        Ok(roots)
    }
}

fn game(study: &Study, seed: u64, line: &str, data: &mut Data, work: &mut Work) -> Result<Game> {
    let report = fit::replay(&study.parent,continuations::matchup(&study.teams,seed)?,seed,line,fit::Purpose::Roots)?;
    if report.meters.iter().any(|m|m.ns==0) { return Err("missing parent work".into()); }
    let parent = Parent {study,roots:&report.roots,tape:report.tape.as_ref().ok_or("missing parent tape")?,
        id:line.split_once('\t').ok_or("missing parent digest")?.0};
    let mut result = Game::default();
    for me in SideId::BOTH {
        result[me.index()] = parent.observe(me,data,work)?;
    }
    Ok(result)
}

fn collect(name: &str, block: usize, path: &Path) -> Result<()> {
    let range = generation::block(name,block)?;
    let mut parents = lines(path)?.skip((range.start-generation::seeds(name)?.start) as usize);
    let study = study()?;
    let mut data = Data::Collect(String::new());
    let mut work = Work::default();
    for seed in range {
        let line = parents.next().ok_or("short parent archive")??;
        game(&study,seed,&line,&mut data,&mut work)?;
    }
    interrupt::checkpoint();
    if let Data::Collect(rows) = data { std::io::stdout().lock().write_all(rows.as_bytes())?; }
    Ok(())
}

fn verify(name: &str, path: &Path, pairs: &Path) -> Result<Vec<Game>> {
    let study = study()?;
    let mut data = Data::Verify(BufReader::new(fs::File::open(pairs)?).lines());
    let mut parents = lines(path)?;
    let mut work = Work::default();
    let mut games = Vec::new();
    for seed in generation::seeds(name)? {
        let line = parents.next().ok_or("short parent archive")??;
        games.push(game(&study,seed,&line,&mut data,&mut work)?);
    }
    let Data::Verify(mut rows) = data else { unreachable!() };
    if parents.next().is_some() || rows.next().is_some() { return Err("extra reply archive rows".into()); }
    let Work {attempted,complete,changed,played,probes,cost} = work;
    println!("{name} source={} parent={} games={} attempted={attempted} complete={complete} changed={changed} continuations={played} iterations={probes}\n{cost:?}",
        study.identity,study.engine.name(),games.len());
    if attempted==0 || complete*10<attempted*9 { return Err("insufficient reply coverage".into()); }
    Ok(games)
}

fn train(games: &[Game]) -> Result<Judge> {
    let model = |i|ridge(games.iter().flatten().flatten().filter_map(|row|row.train(i)),100.);
    Ok(Judge([model(0)?,model(1)?]))
}

fn report(name: &str, games: &[Game], judge: &Judge, path: &Path) -> Result<String> {
    let mut out = BufWriter::new(fs::File::create_new(path.join(format!("{name}.tsv")))?);
    write!(out,"seed\tseat\trequest\tedit\tid\tselected\tparent\tmove\tdelta")?;
    for i in 0..WIDTH { write!(out,"\tx{i}")?; }
    writeln!(out)?;
    let mut digest = Fnv1a::new();
    digest.write(include_bytes!("single.rs"));
    digest.write(include_bytes!("../replies/marginal.rs"));
    let mut samples: [Vec<f64>;3] = array::from_fn(|_|Vec::new());
    let mut available = [0;3];
    let mut changed = [0;3];
    let mut wins = [0;3];
    let mut losses = [0;3];
    for (seed,game) in generation::seeds(name)?.zip(games) {
        let mut delta = [0.;3];
        for (me,roots) in SideId::BOTH.into_iter().zip(game) {
            for row in roots {
                let pick = judge.choose(&row.root.proposals);
                for (i,offer) in row.root.proposals.iter().enumerate() {
                    let Some(p) = offer else { continue; };
                    let selected = Some(i)==pick;
                    let y = row.delta(i);
                    let a = row.root.choices[0];
                    let b = row.root.choices[i+1];
                    for index in [Some(i),selected.then_some(2)].into_iter().flatten() {
                        delta[index]+=0.5*y;
                        available[index]+=1;
                        changed[index]+=usize::from(a!=b);
                        wins[index]+=usize::from(y>0.);
                        losses[index]+=usize::from(y<0.);
                    }
                    let mut record = format!("{seed}\t{me:?}\t{}\t{:?}\t{}\t{selected}\t{}\t{}\t{y}",
                        row.request,p.edit,p.id,format_choice(&a,1),format_choice(&b,1));
                    for x in p.features { record.push_str(&format!("\t{x}")); }
                    writeln!(out,"{record}")?;
                    digest.write(record.as_bytes());
                    digest.write(b"\n");
                }
            }
        }
        for (sample,y) in samples.iter_mut().zip(delta) { sample.push(y); }
    }
    out.flush()?;
    for (i,rows) in samples.iter().enumerate() {
        let label = EDITS.get(i).map_or_else(||"Learned".to_owned(),|e|format!("{e:?}"));
        let (mean,se)=estimate(rows);
        let lower=lower_at(rows,600.);
        println!("{label} offers={} changed={} better={} worse={} mean={mean:.8} se={se:.8} lower={lower:.8}",
            available[i],changed[i],wins[i],losses[i]);
    }
    Ok(hex(&digest.digest()))
}

fn fit(train_path: &Path, a: &Path, held: &Path, b: &Path, dir: &Path) -> Result<()> {
    fit::publish(dir,|path| {
        let games = verify("train",train_path,a)?;
        let judge = train(&games)?;
        let source = report("train",&games,&judge,path)?;
        let mut out = fs::File::create_new(path.join("model.txt"))?;
        writeln!(out,"marginal-reply-1 {source}")?;
        for (edit,model) in EDITS.into_iter().zip(&judge.0) {
            write!(out,"{edit:?} {}",model.intercept)?;
            for w in model.slopes { write!(out," {w}")?; }
            writeln!(out)?;
        }
        out.flush()?;
        let test = verify("test",held,b)?;
        println!("diagnostic={}",report("test",&test,&judge,path)?);
        Ok(())
    })
}

pub(in crate::distill) fn run(args: &[String]) -> Result<()> {
    match args {
        [cmd,name,block,file] if cmd=="collect" => collect(name,block.parse()?,file.as_ref()),
        [cmd,train,a,test,b,out] if cmd=="fit" => fit(train.as_ref(),a.as_ref(),test.as_ref(),b.as_ref(),out.as_ref()),
        _ => Err(super::super::HELP.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SlotAction,intervention::Model};
    use marginal::{Edit,Proposal};

    #[test]
    fn reuse_the_same_terminal_result_only_for_identical_moves() {
        let [a,b,c] = [1,2,3].map(|i|Choice::single(SlotAction::Switch(i)));
        let score = |i:usize,_|Ok(i as f64/2.);
        assert_eq!(outcomes([a,a,a],0,|_,_|panic!()).unwrap(),[0.;3]);
        assert_eq!(outcomes([a,b,a],2,score).unwrap(),[0.,0.5,0.]);
        assert_eq!(outcomes([a,b,b],2,score).unwrap(),[0.,0.5,0.5]);
        assert_eq!(outcomes([a,b,c],1,score).unwrap(),[0.,0.5,1.]);
        assert!(outcomes([a,b,b],0,|_,_|Err("aborted".into())).is_err());
    }

    #[test]
    fn a_zero_or_absent_gain_does_not_change_the_menu() {
        let model = |intercept|Model {intercept,slopes:[0.;WIDTH]};
        let judge = Judge([model(0.),model(0.1)]);
        let offer = |edit|Some(Proposal {edit,id:4,features:[1.;WIDTH]});
        assert_eq!(judge.choose(&[offer(Edit::Restore),None]),None);
        assert_eq!(judge.choose(&[offer(Edit::Restore),offer(Edit::Drop)]),Some(1));
        let judge = Judge([model(0.1),model(0.1)]);
        assert_eq!(judge.choose(&[offer(Edit::Restore),offer(Edit::Drop)]),Some(0));
    }
}
