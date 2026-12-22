use super::{Action, BattleRng, DRAWS, Duration, FULL, Forecast, LegalActions, MctsResult,
            Projection, Row, Slate, State, WIDTH, WORK, distribution, projected};
use crate::{Fnv1a, Policy, hex, map, pace};
use crate::SEARCH_BUDGET;
use std::time::Instant;

pub(crate) const HELP: &str = "Use raw-replies:N or fitted-replies:N to restrict replies on normal moves.
  Five initial 1000-iteration samples precede two timed samples and N fixed batches.
  Prefix paced-visits, raw-replies or fitted-replies with guarded- for a shared 60 ms limit.
  Use guarded-sampled-replies:N to draw one fitted reply per follow-up world.
  The guard polls every 100 visits. Votes include completed iterations only.
  Example: PORYGON_SEARCH=fitted-replies:5 porygon-search projection simple 5 250 609484800 1 trial";
const MODEL: &str = include_str!("../../../evidence/replies/model.txt");
const HEADER: &str = "visits-replies-1 623d40ecf0c18a3e2ab9e9ac7db8a79db5b7ca2b789da3e7f9955c42bc6a53fe";
const KEEP: f64 = 0.85;

enum ForecastRule {
    Raw,
    Fitted(Row),
    Sampled(Row),
}

pub(crate) struct Filter {
    follow: Policy,
    rule: ForecastRule,
}

fn decode(text: &str) -> Option<Row> {
    let mut lines = text.lines();
    if lines.next()?!=HEADER { return None; }
    let mut weights = [0.;WIDTH];
    for (i,w) in weights.iter_mut().enumerate() {
        let (left,right) = lines.next()?.split_once(' ')?;
        *w = left.parse::<f64>().ok()?;
        if !w.is_finite() || !right.parse::<f64>().ok()?.is_finite() || (i>=FULL && *w!=0.) { return None; }
    }
    lines.next().is_none().then_some(weights)
}

pub(super) fn frozen() -> Option<Row> {
    decode(MODEL)
}

pub(crate) fn engine(text: &str) -> Result<Projection,String> {
    let (mode,n) = text.split_once(':').ok_or(HELP)?;
    let follow = pace(n)?;
    let rule = match mode {
        "raw-replies" => ForecastRule::Raw,
        "fitted-replies" => ForecastRule::Fitted(frozen().ok_or("invalid reply coefficients")?),
        "sampled-replies" => ForecastRule::Sampled(frozen().ok_or("invalid reply coefficients")?),
        _ => return Err(HELP.into()),
    };
    let mut engine = Projection::new(Policy::PacedVisits(10))?;
    let mut id = Fnv1a::new();
    for input in [include_bytes!("../replies.rs").as_slice(), include_bytes!("live.rs"),
                  include_bytes!("../../posterior.rs"), MODEL.as_bytes()] {
        id.write(input);
    }
    engine.name.push_str(&format!("-{mode}-{n}-{}",hex(&id.digest())));
    engine.replies = Some(Filter { follow, rule });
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

fn inclusion(masses: &[f64], visits: &[u32]) -> Option<Vec<bool>> {
    let total = masses.iter().sum::<f64>();
    if masses.len()!=visits.len() || !total.is_finite() || total<=0. || masses.iter().any(|x| *x<0.) {
        return None;
    }
    let mut sorted = masses.to_vec();
    sorted.sort_by(|x,y| y.total_cmp(x));
    let mut sum = 0.;
    let threshold = sorted.into_iter().find(|x| { sum += x; sum>=KEEP*total })?;
    let max = visits.iter().max()?;
    Some(masses.iter().zip(visits).map(|(&p,n)| p>=threshold || n==max).collect())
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
        let mut masses = Vec::with_capacity(result.s2.len());
        let mut visits = Vec::with_capacity(result.s2.len());
        for entry in &result.s2 {
            masses.push(mass(index(entry.move_choice)?));
            visits.push(entry.visits);
        }
        let mask = inclusion(&masses,&visits)?;
        Some(result.s2.iter().zip(mask).filter_map(|(node,keep)| keep.then_some(node.move_choice)).collect())
    }
}

fn add(scores: &mut Vec<(Action,f64)>, result: &MctsResult, weight: f64) {
    for node in &result.s1 {
        let p = weight*f64::from(node.visits)/f64::from(result.iteration_count);
        if let Some((_,sum)) = scores.iter_mut().find(|(a,_)| *a==node.move_choice) {
            *sum += p;
        } else {
            scores.push((node.move_choice,p));
        }
    }
}

impl Filter {
    pub(crate) fn rank(&self, engine: &Projection, legal: &LegalActions,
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
            let forecast = slate.features()?;
            let probabilities = match &self.rule {
                ForecastRule::Fitted(w) | ForecastRule::Sampled(w) => distribution(w,&forecast.rows),
                ForecastRule::Raw => forecast.rows.iter().map(|r| r[3]).collect(),
            };
            let offset = matches!(self.rule,ForecastRule::Sampled(_)).then(|| rng.next_u32());
            for (i,(mut state,result)) in worlds.into_iter().enumerate() {
                if expired() { break; }
                let theirs = forecast.condition(&probabilities,&state,&result,offset.map(|n| stratum(n,i)))?;
                eprintln!("reply_options {} {}",result.s2.len(),theirs.len());
                let ours = result.s1.iter().map(|node| node.move_choice).collect();
                let (time,work) = self.follow.limit(i);
                let update = engine.search(&mut state,ours,theirs,time,work,start);
                if !engine.counted(update.iteration_count,work,start) { break; }
                observe(&update);
                add(&mut scores,&update,3.);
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
fn only_the_frozen_full_information_fit_can_guide_replies() {
    assert!(decode(MODEL).is_some());
    for altered in [MODEL.replacen("623d","623e",1),MODEL.replace("0 -0.","1 -0."),
                    MODEL.replace("-0.2615692485187204","inf"),format!("{MODEL}0 0\n")] {
        assert!(decode(&altered).is_none());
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
    for kind in ["paced-visits:11","raw-replies:5","fitted-replies:5","sampled-replies:6"] {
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
