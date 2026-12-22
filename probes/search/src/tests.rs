use super::*;
use pikapro::{Battle, BattleOptions, Seed, SideId};
use pikapro_view::{OwnOverlay, PublicTracker};

#[cfg(porygon_leaf)]
pub(super) fn isolated_process() -> bool {
    let thread = std::thread::current();
    let name = thread.name().unwrap();
    let args = ["--exact",name];
    if std::env::args().skip(1).eq(args) { return true; }
    let run = std::process::Command::new(std::env::current_exe().unwrap()).args(args).output().unwrap();
    let log = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success() && log.contains("1 passed"),"{log}");
    false
}

#[test]
fn visits_budget_matches_donor_batch_boundaries() {
    for threshold in [3550, 3750, 4000, 4100, 4400] {
        let mut state = State::default();
        let (ours, theirs) = state.root_get_all_options();
        let result = perform_mcts(&mut state, ours, theirs, Duration::ZERO, threshold);
        assert_eq!(result.iteration_count, Policy::BudgetedVisits(threshold).iterations(0));
    }
    let schedule = |policy: Policy| (0..policy.budget().0).map(|i| policy.iterations(i)).collect::<Vec<_>>();
    assert_eq!(schedule(Policy::Visits21k), [4000,4000,5000,4000,4000]);
    assert_eq!(schedule(Policy::Visits22k), [4000,5000,4000,5000,4000]);
    for (policy, teams) in [(Policy::SmallPrior, 1024), (Policy::HeuristicFallback, 4096), (Policy::ExchangeOnly, 0)] {
        let agent = Projection::new(policy).unwrap();
        assert_eq!(agent.prior.values().map(Vec::len).sum::<usize>(), 6 * teams);
        if teams == 0 {
            assert!(schedule(policy).is_empty());
        } else {
            assert_eq!(schedule(policy), schedule(Policy::Visits22k));
            check_isolation(policy);
        }
    }
    assert_eq!(schedule(Policy::Race), [2000,2000,2000,2000,4000,4000,4000]);
    check_isolation(Policy::Visits21k);
    check_isolation(Policy::Visits22k);
    for model in [posterior::Model::Uniform, posterior::Model::Calibrated] {
        let policy = Policy::Inference(model);
        assert_eq!(schedule(policy), schedule(Policy::Visits22k));
        check_isolation(policy);
    }
}

#[test]
fn paced_visits_keeps_timed_and_fixed_work_separate() {
    for text in ["", "2", "31", "10k", "4.5"] { assert!(pace(text).is_err()); }
    for batches in 3..=30 {
        let arm = pace(&batches.to_string()).unwrap();
        assert_eq!((0..5).map(|i| arm.iterations(i)).sum::<u32>(), batches * 1000);
    }
    let policy = Policy::PacedVisits(11);
    assert_eq!(policy.budget().0, 5);
    for index in 0..5 {
        let (duration, work) = policy.limit(index);
        let timed = index == 0 || index == 2;
        assert_eq!((duration, work), if timed { (Duration::from_millis(5), 0) }
            else { (Duration::ZERO, if index == 4 { 3000 } else { 4000 }) });
        let mut state = State::default();
        let (ours, theirs) = state.root_get_all_options();
        let result = perform_mcts(&mut state, ours, theirs, duration, work);
        assert!(result.iteration_count > 0 && result.iteration_count.is_multiple_of(1000));
        if !timed { assert_eq!(result.iteration_count, work); }
        let total = result.s1.iter().map(|node| policy.weight(node, result.iteration_count)).sum::<f64>();
        assert!((total - 1.).abs() < 1e-9);
    }
    check_isolation(policy);
}

#[test]
fn calibrated_visits_preserves_sample_count_and_observation_isolation() {
    let policy = visit_budget("4100").unwrap();
    assert_eq!(policy.budget(), (5, 4100));
    assert_eq!(Policy::Visits.budget(), (5, 4000));
    for invalid in ["0", "10001", "", "-1", "5ms"] {
        assert!(visit_budget(invalid).is_err());
    }
    check_isolation(policy);
}

#[test]
fn advice_requires_positive_support_within_one_fifth_of_leader() {
    assert!(close_alternative(10., 8.));
    assert!(!close_alternative(10., 7.99));
    assert!(!close_alternative(0., 0.));
}

#[test]
fn process_clock_is_monotone_and_rejects_invalid_ids() {
    let first = read_clock(libc::CLOCK_PROCESS_CPUTIME_ID).unwrap();
    assert!(read_clock(libc::CLOCK_PROCESS_CPUTIME_ID).unwrap() >= first);
    assert!(read_clock(0x7fff_ffff).is_none());
}

#[test]
fn hidden_sets_and_future_chance_cannot_affect_search_inputs() {
    check_isolation(Policy::Visits);
    check_isolation(Policy::Stratified);
}

fn check_isolation(policy: Policy) {
    check_projection(&Projection::new(policy).unwrap());
}

#[test]
fn complete_unfamiliar_sets_without_opponent_secrets() {
    let mut agent = population::completion::extended().unwrap();
    agent.prior.clear();
    check_projection(&agent);
}

fn check_projection(agent: &Projection) {
    let teams = Teams::gen9ou_sets().unwrap();
    for side in SideId::BOTH {
        let observe = |change| {
            let mut party = [teams.generate(100).unwrap(), teams.generate(101).unwrap()];
            if change {
                for mon in &mut party[side.foe().index()].sets {
                    mon.moves.swap(0,1);
                    mon.item = None;
                }
            }
            let mut battle = Battle::new(Format::gen9_ou(), party,
                BattleOptions::new(Seed::fast(if change { 42 } else { 43 }))).unwrap();
            let mut tracker = PublicTracker::for_format(battle.format());
            let mut rng = BattleRng::new(Seed::fast(91));
            let mut states = Vec::new();
            for step in 0..3 {
                let preview = step == 0;
                for event in battle.drain_events() { tracker.apply(&event); }
                let own = OwnOverlay::from_request(&battle.request_data(side));
                let shown = pikapro::legal::shown_actions(&battle, side, &own.revealed());
                let v = PlayerView::new(side, &tracker, &own);
                let mut offsets = [0;6];
                let state = agent.sample(&v, &shown, &mut rng, &mut offsets, 0).expect("supported observation");
                assert_eq!(state.team_preview, preview);
                assert_eq!(state.side_one.get_active_immutable().hp, own.mons[0].hp as i16);
                if !preview {
                    let name = |species| norm(Format::gen9_ou().dex.species(species).name);
                    assert_eq!(own.mons[0].id, step - 1);
                    assert_eq!(state.side_one.get_active_immutable().id.to_string(), name(own.mons[0].species));
                    let (_, foe) = v.foe_side().active(0).unwrap();
                    assert_eq!(state.side_two.get_active_immutable().id.to_string(), name(foe.species));
                }
                let (actions, _) = state.root_get_all_options();
                let mapped: Vec<_> = actions.into_iter().filter_map(|a| map(a, &shown)).collect();
                assert!(mapped.iter().all(|choice| shown.is_legal(choice)));
                if preview {
                    assert_eq!(mapped.len(), 6);
                    for s in SideId::BOTH { battle.submit(s, Choice::team(&[0,1,2,3,4,5])).unwrap(); }
                } else {
                    assert!(mapped.contains(&Choice::single(SlotAction::Switch(1))));
                    for &action in shown.slot(0) { assert!(mapped.contains(&Choice::single(action))); }
                    if step == 1 {
                        for s in SideId::BOTH {
                            battle.submit(s, Choice::single(SlotAction::Switch(1))).unwrap();
                        }
                    }
                }
                let value = distill::value::Forecast::frozen(true).unwrap().probability(&state);
                assert!((0.0..=1.0).contains(&value));
                states.push((state.serialize(), mapped, value.to_bits()));
            }
            (states, rng.next_u32())
        };
        assert_eq!(observe(false), observe(true));
    }
}

#[test]
fn systematic_samples_cover_classes_without_changing_marginals() {
    let k = Policy::Stratified.budget().0;
    for n in 1..=64 {
        for draw in 0..k {
            let mut counts = vec![0; n];
            for offset in 0..k*n { counts[systematic(n,k,offset,draw)] += 1; }
            assert_eq!(counts, vec![k; n]);
        }
        for offset in 0..k*n {
            let mut counts = vec![0; n];
            for draw in 0..k { counts[systematic(n,k,offset,draw)] += 1; }
            assert!(counts.iter().all(|&c| c == k/n || c == k.div_ceil(n)));
        }
    }
}

#[test]
fn elimination_preserves_scores_and_breaks_ties_in_menu_order() {
    let mut scored = vec![(Action::Move(Slot::M0), 1.), (Action::Move(Slot::M1), 3.),
        (Action::Move(Slot::M2), 2.), (Action::Switch(Index::P2), 1.)];
    finalists(&mut scored);
    assert_eq!(scored, vec![(Action::Move(Slot::M1), 3.), (Action::Move(Slot::M2), 2.),
        (Action::Move(Slot::M0), 1.)]);
}

#[test]
fn values_normalize_within_each_hypothesis() {
    use poke_engine::mcts::MctsSideResult;
    let option = |visits, total_score| MctsSideResult {
        move_choice: Action::Move(Slot::M0), visits, total_score,
    };
    let a = [option(90, 54.), option(40, 4.)];
    let b = [option(10, 5.), option(60, 54.)];
    let score = |policy: Policy, nodes: &[MctsSideResult]| {
        nodes.iter().map(|n| policy.weight(n, 100)).sum::<f64>()
    };
    assert!(score(Policy::Visits, &a) > score(Policy::Visits, &b));
    assert_eq!(score(visit_budget("4100").unwrap(), &a), score(Policy::Visits, &a));
    assert!(score(Policy::Values, &a) < score(Policy::Values, &b));
    assert_eq!(Policy::Values.weight(&option(0, 0.), 100), 0.);
}

#[test]
fn choice_lock_only_applies_to_choice_items_and_disable_is_independent() {
    use poke_engine::engine::items::Items;
    let dex = Format::gen9_ou().dex;
    let mut foe = Side::default();
    let mut public = PublicSide::default();
    let active = foe.get_active();
    active.moves.m0.id = Choices::SURF;
    active.moves.m1.id = Choices::ICEBEAM;
    public.slots[0].choice_move = Some(dex.move_by_name("Surf").unwrap());
    restrict_replies(&mut foe, &public);
    assert!(!foe.get_active().moves.m1.disabled);
    foe.get_active().item = Items::CHOICESCARF;
    restrict_replies(&mut foe, &public);
    assert!(foe.get_active().moves.m1.disabled);
    assert!(!foe.get_active().moves.m0.disabled);
    public.slots[0].disabled_move = public.slots[0].choice_move;
    restrict_replies(&mut foe, &public);
    assert!(foe.get_active().moves.m0.disabled);
}

#[test]
fn wide_samples_keep_the_paced_budget_and_hide_unseen_sets() {
    for policy in [Policy::Wide(10),Policy::Systematic(10)] {
        for i in 0..5 { assert_eq!(policy.limit(i),Policy::PacedVisits(10).limit(i)); }
        check_isolation(policy);
    }
}

#[test]
fn cyclic_quintiles_cover_every_fifth_for_each_phase() {
    for phase in [0,1,u32::MAX/5,u32::MAX/2,u32::MAX-1,u32::MAX] {
        let mut bins = [0;5];
        for i in 0..5 {
            let q = posterior::quantile(phase,i);
            bins[(5.*q) as usize] += 1;
        }
        assert_eq!(bins,[1;5]);
    }
}
