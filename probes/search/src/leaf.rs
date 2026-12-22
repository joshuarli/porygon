use super::{Action, Duration, Fnv1a, Projection, State, distill::value::Forecast, hex, pace};
use poke_engine::{engine::evaluate::evaluate, mcts::{MctsResult, perform_mcts_with_eval}};

pub(super) const HELP: &str = "Patched donor evaluation modes (same batch rules as paced-visits:N):
  scaled-leaf:N uses the calibrated donor logit.
  value-leaf:N uses the Visits terminal model.
  blended-leaf:N averages the donor and Visits scores.
  value-odd:N or blended-odd:N adds one batch to sample 2 on odd turns (N up to 29).
  Example: PORYGON_SEARCH=value-leaf:6 porygon-search projection simple 5 250 543948800 1 trial";

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum Mode {
    Scaled,
    Value,
    ValueOdd,
    Blended,
    BlendedOdd,
}

fn mode(name: &str) -> Option<Mode> {
    match name {
        "scaled-leaf" => Some(Mode::Scaled),
        "value-leaf" => Some(Mode::Value),
        "value-odd" => Some(Mode::ValueOdd),
        "blended-odd" => Some(Mode::BlendedOdd),
        "blended-leaf" => Some(Mode::Blended),
        _ => None,
    }
}

pub(super) fn accepts(text: &str) -> bool {
    text.split_once(':').is_some_and(|(name,_)| mode(name).is_some())
}

pub(super) struct Evaluator {
    mode: Mode,
    model: Forecast,
}

impl Evaluator {
    fn new(mode: Mode) -> Result<Self,String> {
        Ok(Self { mode, model: Forecast::frozen(mode != Mode::Scaled)? })
    }

    fn score(&self, state: &State) -> f32 {
        let learned = (80. * self.model.logit(state)) as f32;
        match self.mode {
            Mode::Blended | Mode::BlendedOdd => 0.5 * (evaluate(state) + learned),
            Mode::Scaled | Mode::Value | Mode::ValueOdd => learned,
        }
    }

    pub(super) fn extra(&self, turn: u16, index: usize) -> u32 {
        if matches!(self.mode,Mode::ValueOdd | Mode::BlendedOdd) && turn%2 == 1 && index == 1 {
            1000
        } else { 0 }
    }

    pub(super) fn search(&self, state: &mut State, ours: Vec<Action>, theirs: Vec<Action>,
                         time: Duration, work: u32) -> MctsResult {
        perform_mcts_with_eval(state,ours,theirs,time,work,&|s| self.score(s),None,None)
    }
}

pub(super) fn engine(text: &str) -> Result<Projection,String> {
    let (name,batches) = text.split_once(':').ok_or("expected evaluator and batch count")?;
    let mode = mode(name).ok_or("unknown evaluator")?;
    let policy = pace(batches)?;
    if matches!(mode,Mode::ValueOdd | Mode::BlendedOdd) && policy == super::Policy::PacedVisits(30) {
        return Err("odd turn scheduling requires at most 29 fixed batches".into());
    }
    let mut engine = Projection::new(policy)?;
    let mut id = Fnv1a::new();
    id.write(include_bytes!("leaf.rs"));
    id.write(include_bytes!("distill/value.rs"));
    id.write(include_bytes!("intervention.rs"));
    id.write(include_bytes!("../evidence/value/value.txt"));
    engine.name.push_str(&format!("-{name}-{}",hex(&id.digest())));
    engine.leaf = Some(Evaluator::new(mode)?);
    Ok(engine)
}

#[test]
fn donor_sigmoid_scales_differences_in_logits() {
    let root = State::default();
    let mut child = root.clone();
    child.side_two.get_active().hp /= 2;
    for mode in [Mode::Scaled,Mode::Value,Mode::Blended] {
        let model = Evaluator::new(mode).unwrap();
        let actual = 0.0125*f64::from(model.score(&child)-model.score(&root));
        let mut expected = model.model.logit(&child)-model.model.logit(&root);
        if mode == Mode::Blended {
            expected = (expected + 0.0125*f64::from(evaluate(&child)-evaluate(&root))) / 2.;
        }
        assert!(actual>0.);
        assert!((actual-expected).abs()<1e-5);
    }
    for invalid in ["other:6","value-leaf:0","scaled-leaf:31","blended-leaf:3:4"] {
        assert!(engine(invalid).is_err());
    }
}

#[test]
fn seeded_search_restores_the_root_and_counts_both_sides() {
    let model = Evaluator::new(Mode::Value).unwrap();
    let mut state = State::default();
    let original = state.serialize();
    let search = |s: &mut State| {
        let (ours,theirs) = s.root_get_all_options();
        let calls = std::cell::Cell::new(0);
        let result = perform_mcts_with_eval(s,ours,theirs,Duration::ZERO,3000,&|position| {
            calls.set(calls.get()+1);
            model.score(position)
        },Some(15),None);
        assert!(calls.get() > 1 && calls.get() <= 3001);
        assert_eq!(result.iteration_count,3000);
        for side in [&result.s1,&result.s2] {
            assert_eq!(side.iter().map(|node| node.visits).sum::<u32>(),3000);
            assert!(side.iter().all(|node| node.total_score.is_finite()));
        }
        assert_eq!(s.serialize(), original);
        [result.s1,result.s2].map(|nodes| nodes.into_iter()
            .map(|n| (n.move_choice,n.visits,n.total_score.to_bits())).collect::<Vec<_>>())
    };
    assert_eq!(search(&mut state),search(&mut state));
}

#[test]
fn partial_batch_adjustment_leaves_timed_samples_and_even_turns_unchanged() {
    assert!(engine("value-odd:30").is_err());
    let controls = [Mode::Scaled,Mode::Value,Mode::Blended];
    for mode in controls.into_iter().chain([Mode::ValueOdd,Mode::BlendedOdd]) {
        let model = Evaluator::new(mode).unwrap();
        for turn in 0..4 {
            let work: Vec<_> = (0..5).map(|i| model.extra(turn,i)).collect();
            if controls.contains(&mode) || turn%2 == 0 { assert_eq!(work,[0;5]); }
            else { assert_eq!(work,[0,1000,0,0,0]); }
        }
    }
}
