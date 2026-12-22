use super::{Action, Agent, BattleRng, Choice, Duration, Fnv1a, LegalActions, OwnMoves, PlayerView,
    Policy, Projection, Request, batches, hex, map};
use poke_engine::mcts::shared::search;
use porygon::student::{Example, Student};

pub(super) const HELP: &str = "Use joint-visits:N or prior-visits:N to share our action statistics over five states.
  Two 5 ms stages and N batches of 1000 iterations (3 to 30) share a 60 ms limit.
  Example: PORYGON_SEARCH=prior-visits:9 porygon-search projection simple 5 250 694681600 1 trial";

pub(super) struct Joint {
    fixed: u32,
    teacher: Option<Student>,
}

pub(super) fn engine(text: &str) -> Result<Projection,String> {
    let (mode,count) = text.split_once(':').ok_or(HELP)?;
    let fixed = batches(count)?;
    let mut engine = Projection::new(Policy::PacedVisits(fixed))?;
    let mut id = Fnv1a::new();
    id.write(include_bytes!("shared.rs"));
    id.write(include_bytes!("../../../poke-engine/src/mcts/shared.rs"));
    let teacher = match mode {
        "joint-visits" => None,
        "prior-visits" => {
            let model = Student::decode(include_str!("../evidence/distill/soft.txt"))?;
            id.write(model.name().as_bytes());
            Some(model)
        }
        _ => return Err(HELP.into()),
    };
    engine.name.push_str(&format!("-{mode}-{}",hex(&id.digest())));
    engine.joint = Some(Joint { fixed, teacher });
    Ok(engine)
}

impl Joint {
    fn prior(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &BattleRng, actions: &[Action])
        -> Option<usize> {
        let policy = self.teacher.as_ref()?;
        Example::new(view,legal,map(*actions.first()?,legal)?)?;
        let selected = policy.decide(view,legal,&mut rng.clone())?;
        actions.iter().position(|&a| map(a,legal)==Some(selected))
    }

    pub(super) fn choose(&self, engine: &Projection, view: &PlayerView<'_>, legal: &LegalActions,
                         rng: &mut BattleRng) -> Option<Choice> {
        if legal.request()==Request::Move && !matches!(view.own.active[0]?.moves,OwnMoves::Moves(_)) {
            return None;
        }
        let start = std::time::Instant::now();
        let mut worlds = Vec::with_capacity(5);
        let mut actions = Vec::new();
        for index in 0..5 {
            let state = engine.sample(view,legal,rng,&mut [0;6],index)?;
            let (mut ours,theirs) = state.root_get_all_options();
            ours.retain(|&a| map(a,legal).is_some());
            if ours.is_empty() || theirs.is_empty() { return None; }
            if index==0 { actions = ours; }
            else if ours!=actions {
                eprintln!("joint incompatible");
                return None;
            }
            worlds.push((state,theirs));
        }
        let prior = self.prior(view,legal,rng,&actions);
        let stop = || start.elapsed()>=crate::SEARCH_BUDGET;
        let result = search(&mut worlds,&actions,prior,self.fixed,Duration::from_millis(5),None,Some(&stop))?;
        let count: u32 = result.visits.iter().sum();
        assert_eq!(count,result.actions.iter().map(|node| node.visits).sum::<u32>());
        if result.interrupted {
            assert!(stop() && count.is_multiple_of(100));
            eprintln!("projection_cutoff {count} {}",(self.fixed+2)*1000);
            if count==0 { return None; }
        } else {
            assert!(count.is_multiple_of(1000) && count>=(self.fixed+2)*1000);
        }
        for visits in &result.visits { eprintln!("projection_iterations {visits}"); }
        eprintln!("samples {}",result.visits.len());
        let best = result.actions.iter().max_by_key(|node| node.visits)?;
        if let Some(i) = prior {
            eprintln!("joint prior {}", if actions[i]==best.move_choice { "agree" } else { "disagree" });
        }
        map(best.move_choice,legal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::State;
    use poke_engine::{engine::evaluate::evaluate, mcts::{MctsSideResult, perform_mcts_with_eval}};

    fn signature(rows: &[MctsSideResult]) -> Vec<(Action,u32,u32)> {
        rows.iter().map(|x| (x.move_choice,x.visits,x.total_score.to_bits())).collect()
    }

    #[test]
    fn interruption_only_returns_complete_donor_iterations() {
        for preview in [true,false] {
            let mut state = State::default();
            state.team_preview = preview;
            let original = state.serialize();
            let (a,b) = state.root_get_all_options();
            let mut run = |stop: Option<&dyn Fn()->bool>| {
                let r = perform_mcts_with_eval(&mut state,a.clone(),b.clone(),Duration::ZERO,
                    3000,&evaluate,Some(19),stop);
                assert_eq!(state.serialize(),original);
                for side in [&r.s1,&r.s2] {
                    assert_eq!(side.iter().map(|m| m.visits).sum::<u32>(),r.iteration_count);
                }
                (r.iteration_count,signature(&r.s1),signature(&r.s2))
            };
            let reference = run(None);
            assert_eq!(run(Some(&|| false)),reference);
            for n in [0,1,7,10,16,29,30] {
                let polls = std::cell::Cell::new(0);
                let result = run(Some(&|| polls.replace(polls.get()+1)>=n));
                assert_eq!(result.0,n*100);
                assert_eq!(polls.get(),(n+1).min(30));
                if n==30 { assert_eq!(result,reference); }
            }
        }
    }

    #[test]
    fn a_single_world_is_bit_identical_to_the_frozen_search() {
        for preview in [false,true] {
            let mut state = State::default();
            state.team_preview = preview;
            let original = state.serialize();
            let (ours,theirs) = state.root_get_all_options();
            let expected = perform_mcts_with_eval(&mut state,ours.clone(),theirs.clone(),
                Duration::ZERO,3000,&evaluate,Some(19),None);
            let mut worlds = [(state,theirs)];
            let result = search(&mut worlds,&ours,None,3,Duration::ZERO,Some(19),None).unwrap();
            assert!(!result.interrupted);
            assert_eq!(signature(&expected.s1),signature(&result.actions));
            assert_eq!(result.visits,[3000]);
            assert_eq!(worlds[0].0.serialize(),original);
        }
    }

    #[test]
    fn joint_deadline_restores_worlds_and_preserves_the_completed_prefix() {
        let mut state = State::default();
        state.team_preview = false;
        let root = state.serialize();
        let (ours,theirs) = state.root_get_all_options();
        for n in [0,1,9,10,11,28,30] {
            let polls = std::cell::Cell::new(0);
            let stop_at = |count: &std::cell::Cell<u32>| count.replace(count.get()+1)>=n;
            let expected = perform_mcts_with_eval(&mut state,ours.clone(),theirs.clone(),
                Duration::ZERO,3000,&evaluate,Some(19),Some(&|| stop_at(&polls)));
            let mut worlds = [(state.clone(),theirs.clone())];
            polls.set(0);
            let result = search(&mut worlds,&ours,None,3,Duration::ZERO,Some(19),Some(&|| stop_at(&polls))).unwrap();
            assert_eq!(signature(&expected.s1),signature(&result.actions));
            assert_eq!(result.visits,[n*100]);
            assert_eq!(result.interrupted,n<30);
            assert_eq!(worlds[0].0.serialize(),root);

            let mut many = vec![worlds[0].clone();5];
            polls.set(0);
            let timed = search(&mut many,&ours,Some(0),3,Duration::from_millis(5),Some(19),
                Some(&|| stop_at(&polls))).unwrap();
            assert!(timed.interrupted);
            assert_eq!(timed.visits.iter().sum::<u32>(),100*n);
            assert_eq!(timed.actions.iter().map(|a| a.visits).sum::<u32>(),100*n);
            assert!(many.iter().all(|(world,_)| world.serialize()==root));
        }
    }

    #[test]
    fn independent_reply_tables_restore_each_world_and_conserve_visits() {
        let state = State::default();
        let (ours,theirs) = state.root_get_all_options();
        let mut worlds = (0..5).map(|i|{
            let mut world = state.clone();
            world.side_two.get_active().hp -= 2*i;
            let mut replies = theirs.clone();
            if i%2==1 { replies.truncate(1); }
            (world,replies)
        }).collect::<Vec<_>>();
        let serialize = |worlds: &[(State,Vec<Action>)]| worlds.iter().map(|(s,_)| s.serialize()).collect::<Vec<_>>();
        let original = serialize(&worlds);
        let mut run = |prior| {
            let r = search(&mut worlds,&ours,prior,4,Duration::ZERO,Some(7),Some(&|| false)).unwrap();
            assert!(!r.interrupted);
            assert!(r.visits.iter().all(|n| (600..1000).contains(n)));
            assert_eq!(r.visits.iter().sum::<u32>(),4000);
            assert!(r.actions.iter().all(|a| a.visits>0 && a.total_score.is_finite()));
            assert_eq!(r.actions.iter().map(|a| a.visits).sum::<u32>(),4000);
            assert_eq!(serialize(&worlds),original);
            signature(&r.actions)
        };
        let first = run(None);
        assert_ne!(first,run(Some(0)));
        assert_eq!(first,run(None));
    }

    #[test]
    fn prior_uses_the_displayed_choice_even_if_donor_order_changes() {
        use crate::{Format, Teams};
        use pikapro::{Battle, BattleOptions, Seed, SideId};
        use pikapro_view::{OwnOverlay, PublicTracker};
        let source = Teams::gen9ou_sets().unwrap();
        let model = engine("prior-visits:9").unwrap();
        let control = engine("joint-visits:9").unwrap();
        assert_ne!(model.name(),control.name());
        let joint = model.joint.as_ref().unwrap();
        for side in SideId::BOTH {
            let observe = |change| {
                let mut parties = [source.generate(100).unwrap(), source.generate(101).unwrap()];
                if change {
                    for set in &mut parties[side.foe().index()].sets {
                        set.item = None;
                        set.moves.swap(0,1);
                    }
                }
                let mut battle = Battle::new(Format::gen9_ou(),parties,
                    BattleOptions::new(Seed::fast(if change { 42 } else { 43 }))).unwrap();
                for s in SideId::BOTH { battle.submit(s, Choice::team(&[0,1,2,3,4,5])).unwrap(); }
                let mut tracker = PublicTracker::for_format(battle.format());
                for event in battle.drain_events() { tracker.apply(&event); }
                let own = OwnOverlay::from_request(&battle.request_data(side));
                let legal = pikapro::legal::shown_actions(&battle,side,&own.revealed());
                let view = PlayerView::new(side,&tracker,&own);
                let mut rng = BattleRng::new(Seed::fast(91));
                let state = model.sample(&view,&legal,&mut rng,&mut [0;6],0).unwrap();
                let (mut actions,_) = state.root_get_all_options();
                actions.retain(|&a| map(a,&legal).is_some());
                assert!(control.joint.as_ref().unwrap().prior(&view,&legal,&rng,&actions).is_none());
                let i = joint.prior(&view,&legal,&rng,&actions).unwrap();
                let selected = actions[i];
                actions.reverse();
                assert_eq!(joint.prior(&view,&legal,&rng,&actions),Some(actions.len()-1-i));
                actions.retain(|a| *a!=selected);
                assert!(joint.prior(&view,&legal,&rng,&actions).is_none());
                (selected,rng.next_u32())
            };
            assert_eq!(observe(true),observe(false));
        }
    }

    #[test]
    fn reject_invalid_prior_and_impossible_roots_before_search() {
        for text in ["joint-visits:0","prior-visits:31","dummy:10","joint-visits","prior-visits:"] {
            assert!(engine(text).is_err());
        }
        let s = State::default();
        let (ours,theirs) = s.root_get_all_options();
        let mut worlds = [(s,theirs)];
        assert!(search(&mut worlds,&ours,Some(ours.len()),3,Duration::ZERO,None,None).is_none());
        worlds[0].1.clear();
        assert!(search(&mut worlds,&ours,None,3,Duration::ZERO,None,None).is_none());
        assert!(search(&mut [],&ours,None,3,Duration::ZERO,None,None).is_none());
    }
}
