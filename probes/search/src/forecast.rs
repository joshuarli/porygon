use super::{Action, Fnv1a, Projection, State, distill::value::Forecast, hex};
use poke_engine::{engine::generate_instructions::generate_instructions_from_move_pair,
    mcts::{MctsResult, MctsSideResult}};

pub(super) struct Sample {
    root: State,
    menu: Vec<Action>,
    replies: Vec<MctsSideResult>,
}

impl Sample {
    pub(super) fn new(root: State, result: &MctsResult) -> Self {
        Self {
            root,
            menu: result.s1.iter().map(|x| x.move_choice).collect(),
            replies: result.s2.clone(),
        }
    }

    fn expected(&self, action: Action, model: &Forecast) -> Option<f64> {
        if !self.menu.contains(&action) { return None; }
        let mut sum = 0.;
        let mut count = 0.;
        for reply in self.replies.iter().filter(|r| r.visits > 0) {
            let branches = generate_instructions_from_move_pair(
                &mut self.root.clone(), &action, &reply.move_choice, true);
            let mut mass = 0.;
            let mut value = 0.;
            for branch in branches {
                let chance = f64::from(branch.percentage);
                if !chance.is_finite() || chance < 0. { return None; }
                if chance == 0. { continue; }
                let mut child = self.root.clone();
                child.apply_instructions(&branch.instruction_list);
                let result = child.battle_is_over();
                let score = if result == 0. { model.probability(&child) }
                    else { f64::from(result > 0.) };
                value += chance * score;
                mass += chance;
            }
            if (mass-100.).abs() > 0.01 { return None; }
            let visits = f64::from(reply.visits);
            sum += visits * (value / mass);
            count += visits;
        }
        (count > 0.).then(|| sum/count)
    }
}

pub(super) fn engine(mode: &str) -> Result<Projection, String> {
    let (name, count) = mode.split_once(':').ok_or("expected forecast-visits:N or static-visits:N")?;
    let mut engine = Projection::new(super::pace(count)?)?;
    let learned = match name {
        "forecast-visits" => true,
        "static-visits" => false,
        _ => return Err("unknown reply evaluator".into()),
    };
    let mut id = Fnv1a::new();
    id.write(include_bytes!("forecast.rs"));
    id.write(include_bytes!("distill/value.rs"));
    id.write(include_bytes!("intervention.rs"));
    id.write(include_bytes!("../evidence/value/value.txt"));
    engine.forecast = Some(Forecast::frozen(learned)?);
    engine.name.push_str(&format!("-{name}-{}", hex(&id.digest())));
    Ok(engine)
}

pub(super) fn gap(samples: &[Sample], choices: [Action;2], model: &Forecast) -> Option<f64> {
    if samples.is_empty() { return None; }
    let mut margin = 0.;
    for sample in samples {
        margin += sample.expected(choices[1], model)? - sample.expected(choices[0], model)?;
    }
    Some(margin / samples.len() as f64)
}

fn finalists(scores: &[(Action,f64)]) -> Option<([Action;2], f64)> {
    let first = scores.iter().max_by(|a,b| a.1.total_cmp(&b.1))?;
    let next = scores.iter().filter(|s| s.0 != first.0).max_by(|a,b| a.1.total_cmp(&b.1))?;
    if !(first.1 > 0. && next.1 >= 0.5 * first.1) { return None; }
    Some(([first.0,next.0],0.04 * (first.1 / next.1).ln()))
}

pub(super) fn choose(scores: &[(Action,f64)], samples: &[Sample], model: &Forecast) -> Option<Action> {
    let (choices, threshold) = finalists(scores)?;
    let Some(delta) = gap(samples, choices, model) else {
        eprintln!("forecast unsupported");
        return None;
    };
    if delta > threshold {
        eprintln!("forecast override {delta:.6} {threshold:.6}");
        Some(choices[1])
    } else {
        eprintln!("forecast retain {delta:.6} {threshold:.6}");
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Choices, MOVES, Slot};

    const HIT: Action = Action::Move(Slot::M0);
    const WAIT: Action = Action::Move(Slot::M1);

    fn final_turn(hit: u32, wait: u32) -> Sample {
        let mut root = State::default();
        for side in [&mut root.side_one,&mut root.side_two] {
            for p in &mut side.pokemon.pkmn { p.hp = 0; }
            let mon = side.get_active();
            mon.hp = 1;
            for (slot,id) in [(Slot::M0,Choices::TACKLE),(Slot::M1,Choices::SPLASH)] {
                let m = &mut mon.moves[&slot];
                m.id = id;
                m.choice = MOVES[&id].clone();
                m.pp = 10;
            }
        }
        root.side_two.get_active().speed = 200;
        let replies = [(HIT,hit),(WAIT,wait)].into_iter()
            .map(|(move_choice,visits)| MctsSideResult { move_choice, visits, total_score: 0. }).collect();
        Sample { root, menu: vec![HIT,WAIT], replies }
    }

    #[test]
    fn faster_rival_can_win_and_branches_are_weighted_without_root_mutation() {
        let mixture = final_turn(3,1);
        let root = mixture.root.serialize();
        for learned in [true,false] {
            let model = Forecast::frozen(learned).unwrap();
            assert_eq!(mixture.expected(HIT, &model), Some(0.25));
            assert_eq!(final_turn(1,0).expected(WAIT, &model), Some(0.));
            assert_eq!(final_turn(0,0).expected(HIT, &model), None);
            assert_eq!(mixture.expected(Action::Move(Slot::M3), &model), None);
        }
        assert_eq!(root, mixture.root.serialize());
    }

    #[test]
    fn revision_requires_shared_support_a_close_vote_and_a_positive_gain() {
        let model = Forecast::frozen(true).unwrap();
        let mut samples = [final_turn(0,1), final_turn(1,0)];
        let a = gap(&samples, [WAIT,HIT], &model).unwrap();
        assert!(a > 0.1);
        assert_eq!(-a, gap(&samples, [HIT,WAIT], &model).unwrap());
        assert_eq!(choose(&[(WAIT,1.),(HIT,0.50)], &samples, &model), Some(HIT));
        assert_eq!(choose(&[(WAIT,1.),(HIT,0.49)], &samples, &model), None);
        assert_eq!(choose(&[(HIT,1.),(WAIT,0.75)], &samples, &model), None);
        samples[1].menu = vec![WAIT];
        assert_eq!(choose(&[(WAIT,1.),(HIT,0.75)], &samples, &model), None);
    }

    #[test]
    fn metric_and_budget_are_bound_to_the_engine() {
        let fitted = engine("forecast-visits:10").unwrap();
        let baseline = engine("static-visits:10").unwrap();
        assert_ne!(fitted.name, baseline.name);
        assert_eq!(fitted.policy, baseline.policy);
        for bad in ["forecast-visits","static-visits:0","other:10"] {
            assert!(engine(bad).is_err());
        }
    }
}
