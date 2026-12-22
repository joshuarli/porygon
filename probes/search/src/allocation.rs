use super::{Action, Agent, BattleRng, Fnv1a, LegalActions, PlayerView, Policy, Projection,
    Request, hex, map};
use poke_engine::mcts::MctsResult;
use porygon::student::{Example, Student};
use std::sync::{Mutex, MutexGuard};

pub(super) struct Allocation {
    credits: Mutex<usize>,
    student: Option<Student>,
}

pub(super) struct Plan<'a> {
    credits: MutexGuard<'a, usize>,
    student: Option<&'a Student>,
    first: Option<Action>,
    support: f64,
}

pub(super) fn engine(mode: &str) -> Result<Projection, String> {
    let (label, policy) = match mode.split_once(':') {
        Some((label, budget)) => (label, super::pace(budget)?),
        None => (mode, Policy::PacedVisits(11)),
    };
    let learned = match label {
        "confidence-visits" => false,
        "distilled-visits" => true,
        _ => return Err("expected confidence-visits or distilled-visits".into()),
    };
    let mut engine = Projection::new(policy)?;
    let mut id = Fnv1a::new();
    id.write(include_bytes!("allocation.rs"));
    let student = if learned {
        let model = Student::decode(include_str!("../evidence/distill/soft.txt"))?;
        id.write(model.name().as_bytes());
        Some(model)
    } else { None };
    let label = if learned { "distilled" } else { "confidence" };
    engine.name.push_str(&format!("-{label}-{}", hex(&id.digest())));
    engine.allocation = Some(Allocation { credits: Mutex::new(0), student });
    Ok(engine)
}

impl Allocation {
    pub(super) fn begin(&self, request: Request) -> Option<Plan<'_>> {
        let mut credits = self.credits.lock().expect("interrupted allocation");
        if matches!(request, Request::TeamPreview { .. }) {
            *credits = 0;
            return None;
        }
        Some(Plan { credits, student: self.student.as_ref(), first: None, support: 0. })
    }
}

impl Plan<'_> {
    pub(super) fn extra(&self) -> usize { if *self.credits > 0 { 2 } else { 0 } }

    fn stop(&mut self, index: usize, action: Action, mass: f64, agrees: impl FnOnce() -> bool) -> bool {
        if index == 5 {
            *self.credits -= 1;
            eprintln!("allocation spent");
        }
        if index >= 3 { return false; }
        if index == 0 { self.first = Some(action); }
        if self.first != Some(action) { self.first = None; }
        self.support += mass;
        if index != 2 || self.first.is_none() || self.support < 1.2 { return false; }
        if !agrees() {
            eprintln!("allocation veto");
            return false;
        }
        *self.credits += 1;
        eprintln!("allocation saved");
        true
    }

    pub(super) fn observe(&mut self, index: usize, result: &MctsResult, v: &PlayerView<'_>,
                          legal: &LegalActions, rng: &BattleRng) -> bool {
        let Some(best) = result.s1.iter().max_by_key(|node| node.visits) else { return false; };
        let mass = f64::from(best.visits) / f64::from(result.iteration_count);
        let student = self.student;
        self.stop(index, best.move_choice, mass, || {
            let Some(policy) = student else { return true; };
            let Some(choice) = map(best.move_choice, legal) else { return false; };
            Example::new(v, legal, choice).is_some() && policy.decide(v, legal, &mut rng.clone()) == Some(choice)
        })
    }
}

#[test]
fn saving_requires_three_matching_leaders_support_and_confirmation() {
    let a = Action::Move(super::Slot::M0);
    let b = Action::Move(super::Slot::M1);
    let allocator = Allocation { credits: Mutex::new(0), student: None };
    for (actions, mass, confirms, save) in [
        ([a,a,a], 0.40, true, true), ([a,b,a], 0.6, true, false),
        ([b,b,a], 0.6, true, false), ([a,a,a], 0.399, true, false),
        ([a,a,a], 0.8, false, false),
    ] {
        assert!(allocator.begin(Request::TeamPreview { bring: 6 }).is_none());
        let mut plan = allocator.begin(Request::Move).unwrap();
        assert_eq!(plan.extra(), 0);
        for (index, action) in actions.into_iter().enumerate() {
            assert_eq!(plan.stop(index, action, mass, || confirms), index == 2 && save);
        }
        drop(plan);
        let mut next = allocator.begin(Request::Move).unwrap();
        assert_eq!(next.extra(), if save { 2 } else { 0 });
        if save {
            assert!(!next.stop(5, b, 1., || panic!("late confirmation")));
            assert_eq!(next.extra(), 0);
        }
    }
}

#[test]
fn credits_and_student_identity_are_local_to_the_arm() {
    let confidence = engine("confidence-visits").unwrap();
    let distilled = engine("distilled-visits").unwrap();
    assert_ne!(confidence.name(), distilled.name());
    let allocator = distilled.allocation.as_ref().unwrap();
    *allocator.credits.lock().unwrap() = 2;
    assert_eq!(confidence.allocation.unwrap().begin(Request::Move).unwrap().extra(), 0);
    assert_eq!(allocator.begin(Request::Move).unwrap().extra(), 2);
    assert!(allocator.begin(Request::TeamPreview { bring: 6 }).is_none());
    assert_eq!(allocator.begin(Request::Move).unwrap().extra(), 0);
}

#[test]
fn calibration_uses_the_same_schedule_as_paced_visits() {
    for invalid in ["confidence-visits:", "distilled-visits:0", "distilled-visits:31", "other:10"] {
        assert!(engine(invalid).is_err());
    }
    let control = engine("confidence-visits:10").unwrap();
    let learned = engine("distilled-visits:10").unwrap();
    assert_eq!(control.policy, Policy::PacedVisits(10));
    assert_eq!(control.policy, learned.policy);
    assert_eq!([3,4].map(|i| learned.policy.iterations(i)), [3000,3000]);
}
