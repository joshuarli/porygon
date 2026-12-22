use super::{Action, Choice, DRAWS, Duration, Forecast, LegalActions, MctsResult, PlayerView,
    Projection, Result, State, distribution, evaluate, interrupt, live, perform_mcts_with_eval,
    preliminary, splitmix64};
use super::super::{Fnv1a, SideId, branches, fit, generation, hex};
use crate::{intervention::{Model,dot,estimate,lower_at,ridge},map};
use std::{fs,io::{BufWriter,Write},path::Path};

const WIDTH: usize = 12;
type Features = [f64;WIDTH];
const ARMS: usize = 5;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Plan { Parent, Focus, Narrow, Wide, Uncertain, Budget }

const OPTIONS: [Plan;ARMS] = [Plan::Focus,Plan::Narrow,Plan::Wide,Plan::Uncertain,Plan::Budget];
const ORIGINAL: [usize;DRAWS] = [0,1,2,3,4];

pub(super) struct Profile {
    pub(super) features: Features,
    gaps: [u32;DRAWS],
}

fn gap(counts: impl Iterator<Item=u32>) -> u32 {
    let (mut a,mut b) = (0,0);
    for v in counts {
        if v>=a { b=a; a=v; } else if v>b { b=v; }
    }
    a-b
}

impl Profile {
    pub(super) fn new(worlds: &[(State,MctsResult)], forecast: &Forecast, p: &[f64]) -> Option<Self> {
        if worlds.len()!=DRAWS || p.len()!=forecast.rows.len() || p.is_empty()
            || p.iter().any(|&x| !x.is_finite() || x<0.) || (1.-p.iter().sum::<f64>()).abs()>1e-6 {
            return None;
        }
        let mut gaps = [0;DRAWS];
        let mut own = Vec::<(Action,u32)>::new();
        for (i,(_,pilot)) in worlds.iter().enumerate() {
            if pilot.iteration_count!=super::WORK { return None; }
            gaps[i]=gap(pilot.s1.iter().map(|n|n.visits));
            for node in &pilot.s1 {
                if let Some((_,sum)) = own.iter_mut().find(|(a,_)|*a==node.move_choice) {
                    *sum+=node.visits;
                } else { own.push((node.move_choice,node.visits)); }
            }
        }
        let total = f64::from(super::WORK)*DRAWS as f64;
        let leader = own.iter().max_by_key(|(_,n)|*n)?.0;
        let agree = worlds.iter().filter(|(_,r)| {
            r.s1.iter().max_by_key(|node|node.visits).is_some_and(|node|node.move_choice==leader)
        }).count();
        let expected = |column:usize| forecast.rows.iter().zip(p).map(|(r,x)|r[column]*x).sum();
        let features = [
            p.iter().map(|x|x*x).sum(),
            p.iter().copied().fold(0.,f64::max),
            expected(0),expected(1),expected(2),expected(6),expected(7),
            f64::from(gap(own.iter().map(|(_,v)|*v)))/total,
            own.iter().map(|(_,n)|(f64::from(*n)/total).powi(2)).sum(),
            agree as f64/DRAWS as f64,
            f64::from(gaps.iter().sum::<u32>())/total,
            f64::from(gaps.iter().max()? - gaps.iter().min()?)/f64::from(super::WORK),
        ];
        features.iter().all(|x|x.is_finite()).then_some(Self {features,gaps})
    }

    pub(super) fn arrange<T>(&self, worlds: &mut [T], plan: Plan) -> Option<()> {
        if worlds.len()!=DRAWS { return None; }
        let mut current=ORIGINAL;
        for (slot,world) in self.order(plan).into_iter().enumerate() {
            let at=current.iter().position(|&i|i==world)?;
            current.swap(slot,at);
            worlds.swap(slot,at);
        }
        Some(())
    }

    pub(super) fn settings(&self, plan: Plan) -> (f64,bool) {
        match plan {
            Plan::Focus => (0.,false),
            Plan::Uncertain if self.features[0]<0.5 => (0.97,true),
            Plan::Wide => (0.97,true),
            Plan::Narrow | Plan::Uncertain => (0.50,true),
            Plan::Parent | Plan::Budget => (live::KEEP,true),
        }
    }

    pub(super) fn order(&self, plan: Plan) -> [usize;DRAWS] {
        if plan!=Plan::Budget { return ORIGINAL; }
        let mut ranked = ORIGINAL;
        ranked.sort_by_key(|&i|(self.gaps[i],i));
        ranked[2..].sort_unstable();
        ranked.swap(1,2);
        ranked
    }
}

pub(super) struct Judge([Model<WIDTH>;ARMS]);

impl Judge {
    pub(super) fn decode(text: &str, header: &str) -> Option<Self> {
        let mut lines=text.lines();
        if lines.next()?!=header { return None; }
        let mut models=Vec::new();
        for plan in OPTIONS {
            let mut fields=lines.next()?.split(' ');
            if fields.next()?!=format!("{plan:?}") { return None; }
            let mut next=||fields.next()?.parse::<f64>().ok().filter(|v|v.is_finite());
            let intercept=next()?;
            let mut slopes=[0.;WIDTH];
            for v in &mut slopes { *v=next()?; }
            if fields.next().is_some() { return None; }
            models.push(Model {intercept,slopes});
        }
        if lines.next().is_some() { return None; }
        Some(Self(models.try_into().ok()?))
    }

    pub(super) fn choose(&self, profile: &Profile) -> Plan {
        let mut best = (0.,Plan::Parent);
        for (rule,model) in OPTIONS.into_iter().zip(&self.0) {
            let gain = model.intercept+dot(&model.slopes,&profile.features);
            if gain>best.0 { best=(gain,rule); }
        }
        best.1
    }
}

struct Vote {
    prefer_other: bool,
    outside: bool,
}

struct Decision {
    request: u32,
    profile: Profile,
    difference: f64,
    parent: Vote,
    trials: [Vote;ARMS],
}

impl Decision {
    fn gain(&self, i: usize) -> f64 {
        (f64::from(self.trials[i].prefer_other)-f64::from(self.parent.prefer_other))*self.difference
    }
}

fn vote(scores: &[(Action,f64)], legal: &LegalActions, pair: [Choice;2]) -> Option<Vote> {
    let mut support = [0.;2];
    for &(action,value) in scores {
        if let Some(i) = pair.iter().position(|&c|Some(c)==map(action,legal)) {
            support[i]+=value;
        }
    }
    let best = scores.iter().max_by(|a,b|a.1.total_cmp(&b.1))?;
    let winner = map(best.0,legal)?;
    Some(Vote {prefer_other:support[1]>support[0],outside:!pair.contains(&winner)})
}

struct Follow {
    world: usize,
    work: u32,
    replies: Vec<Action>,
    result: MctsResult,
}

struct Comparison {
    profile: Profile,
    parent: Vote,
    trials: [Vote;ARMS],
    visits: u64,
}

pub(super) struct Trials {
    pub(super) worlds: Vec<(State,MctsResult)>,
    pub(super) forecast: Forecast,
    pub(super) probabilities: Vec<f64>,
    key: u64,
    cache: Vec<Follow>,
    control: Vec<(Action,f64)>,
}

impl Trials {
    pub(super) fn new(engine: &Projection, v: &PlayerView<'_>, legal: &LegalActions, key: u64) -> Option<Self> {
        let mut worlds = Vec::with_capacity(DRAWS);
        let forecast = preliminary(engine,v,legal,key,|state,result,_,_| {
            let pilot = MctsResult { s1:result.s1.clone(),s2:result.s2.clone(),iteration_count:result.iteration_count };
            worlds.push((state.clone(),pilot));
            Some(())
        })?;
        let probabilities = distribution(&live::frozen()?,&forecast.rows);
        let mut control = Vec::new();
        for (_,result) in &worlds { live::add(&mut control,result,1.); }
        Some(Self {worlds,forecast,probabilities,key,cache:Vec::new(),control})
    }

    pub(super) fn visits(&self) -> u64 {
        u64::from(super::WORK)*DRAWS as u64+self.cache.iter().map(|f|u64::from(f.work)).sum::<u64>()
    }

    pub(super) fn scores(&mut self, order: [usize;DRAWS],
            mut select: impl FnMut(&Self,usize) -> Option<Vec<Action>>) -> Option<Vec<(Action,f64)>> {
        let mut votes = self.control.clone();
        for (slot,world) in order.into_iter().enumerate() {
            let (state,pilot) = &self.worlds[world];
            let replies = select(self,world)?;
            if replies.is_empty() { return None; }
            let work = if matches!(slot,0|2) { 4000 } else { 2000 };
            let index = match self.cache.iter().position(|e|e.world==world && e.work==work && e.replies==replies) {
                Some(i) => i,
                None => {
                    interrupt::checkpoint();
                    let seed = Some(splitmix64(self.key ^ 0xd365574911229bc3 ^ world as u64));
                    let ours = pilot.s1.iter().map(|n|n.move_choice).collect();
                    let result = perform_mcts_with_eval(&mut state.clone(),ours,replies.clone(),
                        Duration::ZERO,work,&evaluate,seed,None);
                    if result.iteration_count!=work { return None; }
                    self.cache.push(Follow {world,work,replies,result});
                    self.cache.len()-1
                }
            };
            live::add(&mut votes,&self.cache[index].result,3.);
        }
        Some(votes)
    }
}

fn compare(engine: &Projection, v: &PlayerView<'_>, legal: &LegalActions, pair: [Choice;2],
           key: u64) -> Option<Comparison> {
    let mut trials = Trials::new(engine,v,legal,key)?;
    let profile = Profile::new(&trials.worlds,&trials.forecast,&trials.probabilities)?;
    let mut run = |plan| {
        let (coverage,protect) = profile.settings(plan);
        let votes = trials.scores(profile.order(plan),|probe,i| {
            let (state,pilot) = &probe.worlds[i];
            probe.forecast.restrict(&probe.probabilities,state,pilot,coverage,protect)
        })?;
        vote(&votes,legal,pair)
    };
    let parent = run(Plan::Parent)?;
    let options = OPTIONS.into_iter().map(run).collect::<Option<Vec<_>>>()?.try_into().ok()?;
    Some(Comparison {profile,parent,trials:options,visits:trials.visits()})
}

type Games = Vec<(u64,[Option<Decision>;2])>;

fn collect(name: &str, parents: &Path, pairs: &Path) -> Result<Games> {
    let engine = generation::parent()?;
    let split = generation::seeds(name)?;
    let mut games: Games = split.clone().map(|seed|(seed,[None,None])).collect();
    let mut attempted = 0;
    let mut complete = 0;
    let mut visits = 0;
    branches::review(name,parents,pairs,|seed,request,v,legal,pair,scores| {
        attempted+=1;
        let i = v.me.index();
        let key = splitmix64(seed)^u64::from(request).rotate_left(32)^i as u64;
        if let Some(out) = compare(&engine,v,legal,pair,key) {
            let row = Decision {request,profile:out.profile,difference:scores[1]-scores[0],
                parent:out.parent,trials:out.trials};
            if games[(seed-split.start) as usize].1[i].replace(row).is_some() {
                return Err("duplicate allocation observation".into());
            }
            complete+=1;
            visits+=out.visits;
        }
        Ok(())
    })?;
    println!("{name} attempted={attempted} complete={complete} complete_iterations={visits}");
    if attempted==0 || 10*complete<9*attempted { return Err("insufficient allocation coverage".into()); }
    Ok(games)
}

fn train(games: &Games) -> Result<Judge> {
    let mut models = Vec::new();
    for i in 0..ARMS {
        let rows = games.iter().flat_map(|(_,g)|g.iter().flatten()).map(|d|(d.profile.features,d.gain(i)));
        models.push(ridge(rows,100.)?);
    }
    Ok(Judge(models.try_into().map_err(|_|"missing allocation rule")?))
}

fn report(name: &str, games: &Games, judge: &Judge, dir: &Path) -> Result<String> {
    let mut out = BufWriter::new(fs::File::create_new(dir.join(format!("{name}.tsv")))?);
    write!(out,"seed\tseat\trequest\tsecond_minus_first\tselected")?;
    for plan in std::iter::once(Plan::Parent).chain(OPTIONS) {
        write!(out,"\t{plan:?}_other\t{plan:?}_outside")?;
    }
    for i in 0..WIDTH { write!(out,"\tx{i}")?; }
    writeln!(out)?;
    let mut samples: [Vec<f64>;ARMS+1] = std::array::from_fn(|_|Vec::new());
    let mut changed = [0;ARMS+1];
    let mut outside = [0;ARMS+1];
    let mut counts = [0;ARMS+1];
    let mut base_outside = 0;
    let mut digest = Fnv1a::new();
    digest.write(include_bytes!("allocation.rs"));
    for (seed,game) in games {
        let mut delta = [0.;ARMS+1];
        for (side,d) in SideId::BOTH.into_iter().zip(game) {
            let Some(row) = d else { continue; };
            let choice = judge.choose(&row.profile);
            let pick = OPTIONS.iter().position(|&p|p==choice).unwrap_or(ARMS);
            counts[pick]+=1;
            base_outside+=usize::from(row.parent.outside);
            let mut line = format!("{seed}\t{side:?}\t{}\t{}\t{choice:?}",row.request,row.difference);
            for result in std::iter::once(&row.parent).chain(&row.trials) {
                line.push_str(&format!("\t{}\t{}",u8::from(result.prefer_other),u8::from(result.outside)));
            }
            for x in row.profile.features { line.push_str(&format!("\t{x}")); }
            line.push('\n');
            digest.write(line.as_bytes());
            out.write_all(line.as_bytes())?;
            for i in 0..=ARMS {
                let j = if i==ARMS { pick } else { i };
                let proposed = row.trials.get(j).unwrap_or(&row.parent);
                outside[i]+=usize::from(proposed.outside);
                changed[i]+=usize::from(proposed.prefer_other!=row.parent.prefer_other);
                if j<ARMS { delta[i]+=row.gain(j)/2.; }
            }
        }
        for (data,x) in samples.iter_mut().zip(delta) { data.push(x); }
    }
    out.flush()?;
    println!("{name} selected={counts:?} parent_outside={base_outside}");
    for (i,data) in samples.iter().enumerate() {
        let label = OPTIONS.get(i).map_or_else(||"Regret".to_owned(),|p|format!("{p:?}"));
        let (mean,se) = estimate(data);
        let lower = lower_at(data,1200.);
        println!("{label} draws={} changes={} outside={} mean={mean:.8} se={se:.8} lower={lower:.8}",
            data.len(),changed[i],outside[i]);
    }
    Ok(hex(&digest.digest()))
}

pub(in crate::distill) fn fit(parents: &Path, pairs: &Path, held: &Path, diagnostic: &Path, dir: &Path) -> Result<()> {
    fit::publish(dir,|path| {
        let training = collect("train",parents,pairs)?;
        let judge = train(&training)?;
        let source = report("train",&training,&judge,path)?;
        let mut weights = fs::File::create_new(path.join("model.txt"))?;
        writeln!(weights,"paired-allocation-1 {source}")?;
        for (plan,model) in OPTIONS.into_iter().zip(&judge.0) {
            write!(weights,"{plan:?} {}",model.intercept)?;
            for w in model.slopes { write!(weights," {w}")?; }
            writeln!(weights)?;
        }
        weights.flush()?;
        let test = collect("test",held,diagnostic)?;
        println!("diagnostic={}",report("test",&test,&judge,path)?);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> Profile { Profile {features:[0.;WIDTH],gaps:[500,10,80,5,10]} }

    #[test]
    fn promote_only_the_two_closest_worlds_and_keep_the_other_order() {
        let mut profile = context();
        assert_eq!(profile.order(Plan::Budget),[3,0,1,2,4]);
        let mut worlds=ORIGINAL;
        profile.arrange(&mut worlds,Plan::Budget).unwrap();
        assert_eq!(worlds,profile.order(Plan::Budget));
        assert!(profile.arrange(&mut worlds[1..],Plan::Budget).is_none());
        for p in [Plan::Parent,Plan::Narrow,Plan::Wide,Plan::Uncertain,Plan::Focus] {
            assert_eq!(profile.order(p),ORIGINAL);
        }
        assert_eq!(gap([4,6,6,1].into_iter()),0);
        assert_eq!(gap([2,3,7].into_iter()),4);
        profile.gaps.fill(2);
        assert_eq!(profile.order(Plan::Budget),[0,2,1,3,4]);
    }

    #[test]
    fn focused_requests_keep_all_ties_and_uncertainty_expands_the_menu() {
        let mut p=context();
        let masses = [0.4,0.4,0.15,0.05];
        let visits = [1,3,8,10];
        let filter = |profile: &Profile,plan| {
            let (coverage,protect) = profile.settings(plan);
            live::include(&masses,&visits,coverage,protect).unwrap()
        };
        assert_eq!(filter(&p,Plan::Focus),[true,true,false,false]);
        assert_eq!(filter(&p,Plan::Narrow),[true,true,false,true]);
        assert_eq!(filter(&p,Plan::Uncertain),[true;4]);
        p.features[0]=0.5;
        assert_eq!(filter(&p,Plan::Uncertain),filter(&p,Plan::Narrow));
        for bad in [f64::NAN,1.1,-0.01] { assert!(live::include(&masses,&visits,bad,true).is_none()); }
    }

    #[test]
    fn refuse_reordered_nonfinite_truncated_and_unpinned_allocation_models() {
        let mut text=String::from("frozen\n");
        for plan in OPTIONS { text.push_str(&format!("{plan:?} 0{}\n"," 0".repeat(WIDTH))); }
        assert_eq!(Judge::decode(&text,"frozen").unwrap().choose(&context()),Plan::Parent);
        assert!(Judge::decode(&text,"other").is_none());
        assert!(Judge::decode(&text.replace("Wide","Focus"),"frozen").is_none());
        assert!(Judge::decode(&text.replacen(" 0"," NaN",1),"frozen").is_none());
        assert!(Judge::decode(&text[..text.len()-2],"frozen").is_none());
        assert!(Judge::decode(&format!("{text}extra"),"frozen").is_none());
    }

    #[test]
    fn charge_only_the_regret_of_changing_the_attempt_relative_to_the_control() {
        let decision = |a,b,x| Decision {request:1,profile:context(),difference:x,
            parent:Vote {prefer_other:a,outside:false},
            trials:std::array::from_fn(|_|Vote {prefer_other:b,outside:true})};
        assert_eq!(decision(false,true,0.5).gain(0),0.5);
        assert_eq!(decision(true,false,1.).gain(0),-1.);
        assert_eq!(decision(true,true,-1.).gain(2),0.);
        assert_eq!(decision(false,true,0.).gain(3),0.);
        let mut judge = Judge(std::array::from_fn(|_|Model {intercept:0.,slopes:[0.;WIDTH]}));
        assert_eq!(judge.choose(&context()),Plan::Parent);
        judge.0[1].intercept=0.03;
        judge.0[3].intercept=0.03;
        assert_eq!(judge.choose(&context()),Plan::Narrow);
    }
}
