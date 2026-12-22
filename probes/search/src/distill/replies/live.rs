use super::{Action, BattleRng, DRAWS, Duration, FULL, Forecast, LegalActions, MctsResult,
            PlayerView, Projection, Row, Slate, State, WIDTH, WORK, distribution, masked, projected};
use crate::{Fnv1a, Policy, hex, map, pace};
use crate::{SEARCH_BUDGET,distill::{self,branches::depth,choices,series::FOLLOW}};
use super::marginal;
use super::allocation::{Judge,Plan,Profile};
use std::time::Instant;

pub(crate) const HELP: &str = "Use raw-replies:N or fitted-replies:N to restrict replies on normal moves.
  Five initial 1000-iteration samples precede two timed samples and N fixed batches.
  Prefix paced-visits, raw-replies or fitted-replies with guarded- for a shared 60 ms limit.
  Use guarded-sampled-replies:N to draw one fitted reply per follow-up world.
  Use guarded-refit-replies:N or guarded-masked-replies:N for the two self-play refits.
  Masked adds five 1000-iteration opponent forecasts without player votes.
  Use guarded-choice-replies:N to narrow player options with the frozen self-play model.
  Use guarded-focus-replies:N, guarded-narrow-replies:N, guarded-wide-replies:N,
  guarded-uncertain-replies:N, guarded-budget-replies:N or guarded-regret-replies:N for allocation.
  Use guarded-marginal-replies:N to restore or drop one opponent reply across samples.
  Use guarded-depth-replies:N to stop after five pilots on low predicted value of further search.
  Both use the original fitted six-batch policy on private retries.
  The guard polls every 100 visits. Votes include completed iterations only.
  Example: PORYGON_SEARCH=fitted-replies:5 porygon-search projection simple 5 250 609484800 1 trial";
const MODEL: &str = include_str!("../../../evidence/replies/model.txt");
const HEADER: &str = "visits-replies-1 623d40ecf0c18a3e2ab9e9ac7db8a79db5b7ca2b789da3e7f9955c42bc6a53fe";
const CHILDREN: &str = include_str!("../../../evidence/generation/replies/model.txt");
const CHILD_HEADER: &str = "reply-forecast-1 8f38cfb0813f302a80b9bd5a4aef44318c4ff24507e4b165597980bd99f92bc0";
const REGRET: &str = include_str!("../../../evidence/regret/model.txt");
const REGRET_HEADER: &str = "paired-allocation-1 d47da266c319d889f62642fba06f468fb311ced47b6e4b44efdb7c59b71a7a3a";
const MARGINAL: &str = include_str!("../../../evidence/direct/marginal/model.txt");
const MARGINAL_HEADER: &str = "marginal-reply-1 0bf65bdf5c5a189ea3ac532f0c7dc444592b4cd1b2b27bc0959dfdee73c298d9";
const DEPTH: &str = include_str!("../../../evidence/direct/depth/model.txt");
const DEPTH_HEADER: &str = "depth-1 9318f0a74ec6ed689ac492ffb51d7dfd12a18ebf34669352965ea9744c19c323";
pub(super) const KEEP: f64 = 0.85;

enum Allocation { Fixed(Plan), Learned(Box<Judge>) }

enum ForecastRule {
    Raw,
    Fitted(Row),
    Sampled(Row),
    Choices(Row,choices::Model),
    Allocate(Row,Allocation),
    Marginal(Row,Box<marginal::Judge>),
    Depth(Row,Box<depth::Policy>),
    Masked { full: Row, public: Row },
}

pub(crate) struct Filter {
    follow: Policy,
    rule: ForecastRule,
    pub(in crate::distill) follow_weight: f64,
}

fn decode(text: &str, header: &str) -> Option<[Row;2]> {
    let mut lines = text.lines();
    if lines.next()?!=header { return None; }
    let mut weights = [[0.;WIDTH];2];
    for i in 0..WIDTH {
        let (left,right) = lines.next()?.split_once(' ')?;
        let a = left.parse::<f64>().ok()?;
        let b = right.parse::<f64>().ok()?;
        if !a.is_finite() || !b.is_finite() || (i>=FULL && a!=0.) { return None; }
        weights[0][i] = a;
        weights[1][i] = b;
    }
    lines.next().is_none().then_some(weights)
}

pub(super) fn frozen() -> Option<Row> {
    Some(decode(MODEL,HEADER)?[0])
}

pub(crate) fn engine(text: &str) -> Result<Projection,String> {
    let (mode,n) = text.split_once(':').ok_or(HELP)?;
    let follow = pace(n)?;
    let mut source = MODEL;
    let rule = match mode {
        "raw-replies" => ForecastRule::Raw,
        "marginal-replies" => ForecastRule::Marginal(frozen().ok_or("invalid reply coefficients")?,
            Box::new(marginal::Judge::decode(MARGINAL,MARGINAL_HEADER).ok_or("invalid marginal model")?)),
        "depth-replies" => ForecastRule::Depth(frozen().ok_or("invalid reply coefficients")?,
            Box::new(depth::Policy::decode(DEPTH,DEPTH_HEADER).ok_or("invalid depth model")?)),
        "focus-replies" | "narrow-replies" | "wide-replies" | "uncertain-replies" |
        "budget-replies" | "regret-replies" => {
            let rule=match mode {
                "focus-replies" => Allocation::Fixed(Plan::Focus),
                "narrow-replies" => Allocation::Fixed(Plan::Narrow),
                "wide-replies" => Allocation::Fixed(Plan::Wide),
                "uncertain-replies" => Allocation::Fixed(Plan::Uncertain),
                "budget-replies" => Allocation::Fixed(Plan::Budget),
                "regret-replies" => Allocation::Learned(Box::new(
                    Judge::decode(REGRET,REGRET_HEADER).ok_or("invalid paired allocation model")?)),
                _ => return Err(HELP.into()),
            };
            ForecastRule::Allocate(frozen().ok_or("invalid reply coefficients")?,rule)
        }
        "fitted-replies" => ForecastRule::Fitted(frozen().ok_or("invalid reply coefficients")?),
        "sampled-replies" => ForecastRule::Sampled(frozen().ok_or("invalid reply coefficients")?),
        "choice-replies" => ForecastRule::Choices(frozen().ok_or("invalid reply coefficients")?,
            choices::Model::decode(choices::MODEL).ok_or("invalid choice coefficients")?),
        "refit-replies" | "masked-replies" => {
            source = CHILDREN;
            let [full,public] = decode(source,CHILD_HEADER).ok_or("invalid self-play reply coefficients")?;
            if mode=="refit-replies" { ForecastRule::Fitted(full) }
            else { ForecastRule::Masked { full,public } }
        }
        _ => return Err(HELP.into()),
    };
    let mut engine = Projection::new(Policy::PacedVisits(10))?;
    let mut id = Fnv1a::new();
    for input in [include_bytes!("../replies.rs").as_slice(), include_bytes!("live.rs"),
                  include_bytes!("../../posterior.rs"), source.as_bytes()] {
        id.write(input);
    }
    if let ForecastRule::Allocate(_,allocation)=&rule {
        id.write(include_bytes!("allocation.rs"));
        if matches!(allocation,Allocation::Learned(_)) { id.write(REGRET.as_bytes()); }
    }
    if matches!(rule,ForecastRule::Marginal(..)) {
        id.write(include_bytes!("allocation.rs"));
        id.write(include_bytes!("marginal.rs"));
        id.write(MARGINAL.as_bytes());
    }
    if matches!(rule,ForecastRule::Depth(..)) {
        id.write(include_bytes!("../branches/depth.rs"));
        id.write(DEPTH.as_bytes());
    }
    if matches!(rule,ForecastRule::Choices(..) | ForecastRule::Depth(..)) {
        id.write(include_bytes!("../choices.rs"));
        id.write(choices::MODEL.as_bytes());
    }
    engine.name.push_str(&format!("-{mode}-{n}-{}",hex(&id.digest())));
    engine.replies = Some(Filter { follow, rule, follow_weight:3. });
    Ok(engine)
}

pub(crate) fn guarded(text: &str) -> Result<Projection,String> {
    let mode = text.strip_prefix("guarded-").ok_or(HELP)?;
    let mut engine = if let Some(n) = mode.strip_prefix("paced-visits:") {
        Projection::new(pace(n)?)?
    } else { engine(mode)? };
    engine.guarded = true;
    engine.name.push_str("-guarded");
    Ok(engine)
}

fn adjust(weights: &mut Row, settings: [f64;4]) -> Option<f64> {
    if !settings.iter().all(|x|(-1.0..=1.).contains(x)) { return None; }
    let [tera,switch,concentration,vote] = settings;
    let slope = 1.5_f64.powf(concentration);
    for w in &mut *weights { *w *= slope; }
    weights[0] += 4_f64.ln()*tera;
    weights[1] += 4_f64.ln()*switch;
    Some(3.*2_f64.powf(vote))
}

pub(in crate::distill) fn shift(engine: &mut Projection, settings: [f64;4]) -> Result<(),String> {
    let Some(Filter { rule:ForecastRule::Fitted(weights),follow_weight,.. }) = engine.replies.as_mut()
        else { return Err("expected original fitted replies".into()); };
    if !engine.guarded || Some(*weights)!=frozen() || *follow_weight!=3. {
        return Err("expected unchanged guarded parent".into());
    }
    *follow_weight=adjust(weights,settings).ok_or("reply shift outside training range")?;
    let mut id = Fnv1a::new();
    for x in settings { id.write(&x.to_le_bytes()); }
    engine.name.push_str(&format!("-shift-{}",hex(&id.digest())));
    Ok(())
}

pub(super) fn refitted() -> Option<Row> {
    Some(decode(CHILDREN,CHILD_HEADER)?[0])
}

pub(super) fn inclusion(masses: &[f64], visits: &[u32]) -> Option<Vec<bool>> {
    include(masses,visits,KEEP,true)
}

pub(super) fn include(masses: &[f64], visits: &[u32], coverage: f64, protect: bool) -> Option<Vec<bool>> {
    if !(0.0..=1.).contains(&coverage) { return None; }
    let total = masses.iter().sum::<f64>();
    if masses.len()!=visits.len() || !total.is_finite() || total<=0. || masses.iter().any(|x| *x<0.) {
        return None;
    }
    let mut sorted = masses.to_vec();
    sorted.sort_by(|x,y| y.total_cmp(x));
    let mut sum = 0.;
    let threshold = sorted.into_iter().find(|x| { sum += x; sum>=coverage*total })?;
    let max = visits.iter().max()?;
    Some(masses.iter().zip(visits).map(|(&p,n)| p>=threshold || (protect && n==max)).collect())
}

fn quantile(masses: &[f64], draw: f64) -> Option<usize> {
    let total = masses.iter().sum::<f64>();
    if !(0.0..1.).contains(&draw) || total<=0. || !total.is_finite() || masses.iter().any(|&m| m<0.) {
        return None;
    }
    let mut cumulative = 0.;
    masses.iter().position(|&m| {
        cumulative += m;
        cumulative/total > draw
    })
}

fn stratum(offset: u32, world: usize) -> f64 {
    (f64::from(offset)/4294967296. + world as f64/DRAWS as f64).fract()
}

impl Forecast {
    fn condition(&self, probabilities: &[f64], root: &State, result: &MctsResult, draw: Option<f64>) -> Option<Vec<Action>> {
        let index = |action| self.actions.binary_search(&projected(&root.side_two,action)?).ok();
        let mass = |i: usize| probabilities[i]/self.rows[i][2];
        if let Some(q) = draw {
            let mut masses = vec![0.;self.actions.len()];
            let mut actions = vec![None;self.actions.len()];
            for entry in &result.s2 {
                let i = index(entry.move_choice)?;
                if actions[i].replace(entry.move_choice).is_some() { return None; }
                masses[i] = mass(i);
            }
            return Some(vec![actions[quantile(&masses,q)?]?]);
        }
        self.restrict(probabilities,root,result,KEEP,true)
    }

    pub(super) fn restrict(&self, probabilities: &[f64], root: &State, result: &MctsResult,
                           coverage: f64, protect: bool) -> Option<Vec<Action>> {
        let mut masses = Vec::with_capacity(result.s2.len());
        let mut visits = Vec::with_capacity(result.s2.len());
        for entry in &result.s2 {
            let i = self.actions.binary_search(&projected(&root.side_two,entry.move_choice)?).ok()?;
            masses.push(probabilities.get(i)?/self.rows[i][2]);
            visits.push(entry.visits);
        }
        let mask = include(&masses,&visits,coverage,protect)?;
        Some(result.s2.iter().zip(mask).filter_map(|(node,keep)| keep.then_some(node.move_choice)).collect())
    }
}

pub(super) fn add(scores: &mut Vec<(Action,f64)>, result: &MctsResult, weight: f64) {
    for node in &result.s1 {
        let p = weight*f64::from(node.visits)/f64::from(result.iteration_count);
        if let Some((_,sum)) = scores.iter_mut().find(|(a,_)| *a==node.move_choice) {
            *sum += p;
        } else {
            scores.push((node.move_choice,p));
        }
    }
}

fn conceal(slate: &mut Slate, engine: &Projection, v: &PlayerView<'_>, worlds: &[(State,MctsResult)],
           rng: &mut BattleRng, start: Instant) -> Option<()> {
    let mut public = Slate::default();
    for (state,_) in worlds {
        if start.elapsed()>=SEARCH_BUDGET { return None; }
        let mut hidden = masked(engine,v,state,rng)?;
        let (ours,theirs) = hidden.root_get_all_options();
        if ours.is_empty() || theirs.is_empty() { return None; }
        let result = engine.search(&mut hidden,ours,theirs,Duration::ZERO,WORK,start);
        eprintln!("mask_iterations {}",result.iteration_count);
        if !engine.counted(result.iteration_count,WORK,start) || result.iteration_count!=WORK {
            return None;
        }
        public.record(&state.side_two,&result,1)?;
    }
    for (reply,[_,counts]) in public.0 {
        slate.0.entry(reply).or_default()[1] = counts;
    }
    Some(())
}

fn narrow(result: &MctsResult, legal: &LegalActions, keep: &[crate::Choice]) -> Option<Vec<Action>> {
    let best = result.s1.iter().map(|node|node.visits).max()?;
    let mut actions = Vec::new();
    for node in &result.s1 {
        let choice = map(node.move_choice,legal)?;
        if node.visits==best || keep.contains(&choice) { actions.push(node.move_choice); }
    }
    Some(actions)
}

impl Filter {
    fn limit(&self, i: usize, retry: bool) -> (Duration,u32) {
        if retry && matches!(self.rule,ForecastRule::Depth(..) | ForecastRule::Marginal(..)) {
            return Policy::PacedVisits(FOLLOW).limit(i);
        }
        let (time,work) = self.follow.limit(i);
        if work==0 && matches!(self.rule,ForecastRule::Masked { .. }) {
            (Duration::from_micros(3400),0)
        } else { (time,work) }
    }

    pub(crate) fn rank(&self, engine: &Projection, v: &PlayerView<'_>, legal: &LegalActions,
                       rng: &mut BattleRng, mut observe: impl FnMut(&MctsResult),
                       mut sample: impl FnMut(&mut BattleRng,usize) -> Option<State>) -> Option<Vec<(Action,f64)>> {
        let start = Instant::now();
        let expired = || start.elapsed()>=SEARCH_BUDGET;
        let mut worlds = Vec::with_capacity(DRAWS);
        let mut slate = Slate::default();
        let mut scores = Vec::new();
        for i in 0..DRAWS {
            if i>0 && expired() { break; }
            let state = sample(rng,i)?;
            let (mut ours,theirs) = state.root_get_all_options();
            ours.retain(|&a| map(a,legal).is_some());
            if ours.is_empty() || theirs.is_empty() { return None; }
            let result = engine.search(&mut state.clone(),ours,theirs,Duration::ZERO,WORK,start);
            if !engine.counted(result.iteration_count,WORK,start) { break; }
            if result.iteration_count==WORK { slate.record(&state.side_two,&result,0)?; }
            observe(&result);
            add(&mut scores,&result,1.);
            worlds.push((state,result));
        }
        let mut calls = worlds.len();
        if calls==DRAWS && !expired() {
            let mut shortlist = None;
            let weights = match &self.rule {
                ForecastRule::Fitted(w) | ForecastRule::Sampled(w) | ForecastRule::Allocate(w,_) => Some(w),
                ForecastRule::Marginal(w,_) => Some(w),
                ForecastRule::Depth(w,model) => {
                    if !v.own.updated {
                        let menu=distill::menu(legal);
                        let counts=worlds.iter().map(|(_,r)|distill::counts(r,legal,&menu)).collect::<Option<Vec<_>>>()?;
                        let stop=model.stop(legal.slot(0),&counts)?;
                        eprintln!("depth_stop {stop}");
                        if stop {
                            eprintln!("samples {calls}");
                            return Some(scores);
                        }
                    }
                    Some(w)
                }
                ForecastRule::Choices(w,model) => {
                    if !v.own.updated { shortlist = Some(model.shortlist(legal,&worlds)?); }
                    Some(w)
                }
                ForecastRule::Masked { full,public } => {
                    if conceal(&mut slate,engine,v,&worlds,rng,start).is_some() {
                        eprintln!("mask_complete");
                        Some(public)
                    } else {
                        eprintln!("mask_incomplete");
                        Some(full)
                    }
                }
                ForecastRule::Raw => None,
            };
            let forecast = slate.features()?;
            let probabilities = match weights {
                Some(w) => distribution(w,&forecast.rows),
                None => forecast.rows.iter().map(|r| r[3]).collect(),
            };
            let restriction=if let ForecastRule::Allocate(_,allocation)=&self.rule {
                let profile=Profile::new(&worlds,&forecast,&probabilities)?;
                let plan=match allocation {
                    Allocation::Fixed(plan) => *plan,
                    Allocation::Learned(judge) => judge.choose(&profile),
                };
                profile.arrange(&mut worlds,plan)?;
                eprintln!("allocation {plan:?}");
                Some(profile.settings(plan))
            } else { None };
            let edits=if let ForecastRule::Marginal(_,judge)=&self.rule && !v.own.updated {
                let options=marginal::Options::new(&worlds,&forecast,&probabilities)?;
                let index=judge.choose(&options.alternatives);
                eprintln!("marginal {}",match index { Some(0)=>"restore",Some(1)=>"drop",_=>"keep" });
                Some((options,index))
            } else { None };
            let offset = matches!(self.rule,ForecastRule::Sampled(_)).then(|| rng.next_u32());
            for (i,(mut state,result)) in worlds.into_iter().enumerate() {
                if expired() { break; }
                let theirs=if let Some((options,index))=&edits {
                    let proposal=index.and_then(|j|options.alternatives[j].as_ref());
                    options.apply(i,proposal)?
                } else if let Some((coverage,protect))=restriction {
                    forecast.restrict(&probabilities,&state,&result,coverage,protect)?
                } else {
                    forecast.condition(&probabilities,&state,&result,offset.map(|n|stratum(n,i)))?
                };
                eprintln!("reply_options {} {}",result.s2.len(),theirs.len());
                let ours = if let Some(keep) = &shortlist {
                    let actions = narrow(&result,legal,keep)?;
                    eprintln!("own_options {} {}",result.s1.len(),actions.len());
                    actions
                } else { result.s1.iter().map(|node| node.move_choice).collect() };
                let (time,work) = self.limit(i,v.own.updated);
                let update = engine.search(&mut state,ours,theirs,time,work,start);
                if !engine.counted(update.iteration_count,work,start) { break; }
                observe(&update);
                add(&mut scores,&update,self.follow_weight);
                calls += 1;
            }
        }
        eprintln!("samples {calls}");
        Some(scores)
    }
}

#[test]
fn protect_local_leaders_and_cutoff_ties() {
    assert_eq!(inclusion(&[0.9,0.04,0.06],&[1,5,4]),Some(vec![true,true,false]));
    assert_eq!(inclusion(&[0.8,0.1,0.1],&[8,1,1]),Some(vec![true,true,true]));
    assert_eq!(inclusion(&[0.03,0.35,0.02],&[1,8,1]),Some(vec![false,true,false]));
    assert!(inclusion(&[f64::NAN],&[1]).is_none());
    assert!(inclusion(&[0.],&[1]).is_none());
    assert!(inclusion(&[1.],&[]).is_none());
}

#[test]
fn only_pinned_complete_coefficients_can_guide_replies() {
    assert!(decode(MODEL,HEADER).is_some());
    for altered in [MODEL.replacen("623d","623e",1),MODEL.replace("0 -0.","1 -0."),
                    MODEL.replace("-0.2615692485187204","inf"),format!("{MODEL}0 0\n")] {
        assert!(decode(&altered,HEADER).is_none());
    }
    for mode in ["", "raw-replies:2", "other:7", "fitted-replies:31"] { assert!(engine(mode).is_err()); }
    let fitted = engine("fitted-replies:5").unwrap();
    let raw = engine("raw-replies:5").unwrap();
    assert_ne!(raw.name,fitted.name);
    assert_eq!(fitted.policy,Policy::PacedVisits(10));
    assert_eq!(fitted.replies.unwrap().follow,Policy::PacedVisits(5));
    assert!(matches!(raw.replies.unwrap().rule,ForecastRule::Raw));
}

#[test]
fn guarded_modes_preserve_the_selected_policy_and_bind_the_deadline() {
    for kind in ["paced-visits:11","raw-replies:5","fitted-replies:5","sampled-replies:6","refit-replies:6","masked-replies:3","choice-replies:6"] {
        let model = guarded(&format!("guarded-{kind}")).unwrap();
        let plain = if let Some(n) = kind.strip_prefix("paced-visits:") {
            Projection::new(pace(n).unwrap()).unwrap()
        } else { engine(kind).unwrap() };
        assert_eq!(model.policy,plain.policy);
        assert!(model.guarded && !plain.guarded);
        assert_eq!(model.name,format!("{}-guarded",plain.name));
        let expired = Instant::now()-SEARCH_BUDGET;
        assert!(!model.counted(0,4000,expired));
        assert!(model.counted(100,4000,expired));
        assert!(model.counted(1300,0,expired));
    }
    for text in ["guarded-","guarded-paced-visits:0","raw-replies:5","guarded-joint-visits:9"] {
        assert!(guarded(text).is_err());
    }
}

#[test]
fn systematic_draws_skip_zero_mass_and_preserve_marginal_probability() {
    assert_eq!(quantile(&[0.,0.25,0.75],0.),Some(1));
    assert_eq!(quantile(&[0.,0.25,0.75],0.25),Some(2));
    assert!(quantile(&[0.,0.],0.75).is_none());
    assert!(quantile(&[1.,f64::NAN],0.1).is_none());
    assert!(quantile(&[-0.1,1.1],0.1).is_none());
    assert!(quantile(&[1.],1.).is_none());
    for offset in [0,1,u32::MAX/3,u32::MAX] {
        let mut hits = [0;4];
        for i in 0..DRAWS {
            let action = quantile(&[1.,0.,2.,2.],stratum(offset,i)).unwrap();
            hits[action]+=1;
        }
        assert_eq!(hits,[1,0,2,2]);
    }
}

#[test]
fn sample_the_same_local_reply_after_reordering_the_donor_menu() {
    use poke_engine::mcts::MctsSideResult;
    let state = State::default();
    let a = Action::Move(poke_engine::state::PokemonMoveIndex::M0);
    let b = Action::MoveTera(poke_engine::state::PokemonMoveIndex::M0);
    let node = |move_choice| MctsSideResult { move_choice, visits: 500, total_score: 250. };
    let mut result = MctsResult { s1:vec![], s2:vec![node(a),node(b)], iteration_count:1000 };
    let actions = [a,b].map(|m| projected(&state.side_two,m).unwrap()).to_vec();
    let mut rows = vec![[0.;WIDTH];2];
    rows[0][2] = 1.;
    rows[1][2] = 0.25;
    let forecast = Forecast { actions, rows };
    for _ in 0..2 {
        let sample = |q| forecast.condition(&[0.8,0.2],&state,&result,Some(q)).unwrap();
        assert_eq!(sample(0.49),vec![a]);
        assert_eq!(sample(0.51),vec![b]);
        result.s2.reverse();
    }
    result.s2.pop();
    assert_eq!(forecast.condition(&[0.001,0.999],&state,&result,Some(0.99)),Some(vec![a]));
}

#[test]
fn only_the_expanded_fit_can_use_concealed_searches() {
    let [full,public] = decode(CHILDREN,CHILD_HEADER).unwrap();
    assert_eq!(full[FULL..],[0.;WIDTH-FULL]);
    assert_ne!(public[FULL..],[0.;WIDTH-FULL]);
    assert!(decode(CHILDREN,HEADER).is_none());
    assert!(decode(MODEL,CHILD_HEADER).is_none());
    assert!(decode(&CHILDREN.replacen(" 0.4267590998747225"," NaN",1),CHILD_HEADER).is_none());
    let refit = guarded("guarded-refit-replies:6").unwrap();
    let masked = guarded("guarded-masked-replies:3").unwrap();
    assert_ne!(refit.name,masked.name);
    assert_ne!(refit.name,guarded("guarded-fitted-replies:6").unwrap().name);
    for i in 0..DRAWS {
        let plain = refit.replies.as_ref().unwrap().limit(i,false);
        let short = masked.replies.as_ref().unwrap().limit(i,false);
        assert_eq!(plain,Policy::PacedVisits(6).limit(i));
        if i==0 || i==2 { assert_eq!(short,(Duration::from_micros(3400),0)); }
        else { assert_eq!(short,(Duration::ZERO,1000)); }
    }
    let ForecastRule::Fitted(a) = refit.replies.unwrap().rule else { panic!() };
    let ForecastRule::Masked { full:b,public:c } = masked.replies.unwrap().rule else { panic!() };
    assert_eq!((a,b,c),(full,full,public));
    let mut rows = [[0.;WIDTH];2];
    rows[1][WIDTH-1] = 1.;
    assert_eq!(distribution(&a,&rows),[0.5;2]);
    assert!(distribution(&c,&rows)[1]>0.5);
}

#[test]
fn the_global_player_menu_preserves_local_leaders_and_legality() {
    use crate::{Choice,PARTY,Request,SlotAction};
    use poke_engine::mcts::MctsSideResult;
    let mut slots = std::array::from_fn(|_| pikapro::legal::SlotActions::default());
    for i in 1..=4 { slots[0].push(SlotAction::Switch(i)); }
    let menu = LegalActions::from_slots(Request::Move,slots,1,6,4);
    let node = |i,visits| MctsSideResult { move_choice:Action::Switch(PARTY[i]),visits,total_score:0. };
    let mut result = MctsResult { s1:vec![node(3,400),node(4,100),node(1,100),node(2,400)],
        s2:Vec::new(),iteration_count:1000 };
    let keep = [Choice::single(SlotAction::Switch(1))];
    assert_eq!(narrow(&result,&menu,&keep),Some([3,1,2].map(|i|Action::Switch(PARTY[i])).to_vec()));
    result.s1[0] = node(5,400);
    assert!(narrow(&result,&menu,&keep).is_none());
}

#[test]
fn the_live_allocations_bind_their_rule_and_the_recorded_training_sample() {
    let mut ids=std::collections::HashSet::new();
    for name in ["focus","narrow","wide","uncertain","budget","regret","fitted"] {
        let mode=format!("guarded-{name}-replies:6");
        let engine=guarded(&mode).unwrap();
        assert!(engine.guarded);
        assert!(ids.insert(engine.name));
    }
    assert!(Judge::decode(REGRET,REGRET_HEADER).is_some());
    assert!(Judge::decode(REGRET,HEADER).is_none());
    assert!(guarded("guarded-regret-replies:0").is_err());
}

#[test]
fn the_tilt_changes_class_odds_before_local_restriction() {
    let mut weights = frozen().unwrap();
    let base = weights;
    assert_eq!(adjust(&mut weights,[0.;4]),Some(3.));
    assert_eq!(weights,base);
    let mut rows = [[0.;WIDTH];3];
    rows[1][0] = 1.;
    rows[2][1] = 1.;
    let p = distribution(&weights,&rows);
    assert_eq!(adjust(&mut weights,[1.,-1.,1.,-1.]),Some(1.5));
    let q = distribution(&weights,&rows);
    for (i,r) in [(1,4.),(2,0.25)] {
        assert!((q[i]/q[0]-r*(p[i]/p[0]).powf(1.5)).abs()<1e-12);
    }
    for bad in [1.001,-1.001,f64::NAN,f64::INFINITY] {
        let mut same=base;
        assert!(adjust(&mut same,[0.,0.,bad,0.]).is_none());
        assert_eq!(same,base);
    }
}

#[test]
fn both_value_policies_reject_misidentified_models_and_revert_to_parent_on_retries() {
    assert!(marginal::Judge::decode(MARGINAL,HEADER).is_none());
    assert!(marginal::Judge::decode(&MARGINAL.replace("Drop","Restore"),MARGINAL_HEADER).is_none());
    assert!(marginal::Judge::decode(&MARGINAL.replace("Restore ","Restore NaN "),MARGINAL_HEADER).is_none());
    assert!(marginal::Judge::decode(&format!("{MARGINAL}bad"),MARGINAL_HEADER).is_none());
    assert!(depth::Policy::decode(DEPTH,MARGINAL_HEADER).is_none());
    assert!(depth::Policy::decode(&format!("{DEPTH}bad"),DEPTH_HEADER).is_none());
    let base=guarded("guarded-fitted-replies:6").unwrap();
    let mut names=std::collections::HashSet::from([base.name]);
    for (method,n) in [("marginal",5),("depth",11)] {
        let engine=guarded(&format!("guarded-{method}-replies:{n}")).unwrap();
        assert!(engine.guarded);
        assert!(names.insert(engine.name));
        let filter=engine.replies.unwrap();
        for i in 0..DRAWS {
            assert_eq!(filter.limit(i,false),Policy::PacedVisits(n).limit(i));
            assert_eq!(filter.limit(i,true),Policy::PacedVisits(FOLLOW).limit(i));
        }
    }
}
