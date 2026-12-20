use super::*;
use pikapro::{SlotAction, data::Nature};
use porygon::contract::{Stream, stream_seed};

fn teams() -> [Team; 2] {
    let source = Teams::gen9ou_sets().unwrap();
    [18000000, 18000000 ^ porygon::teams::OPPONENT_MASK].map(|s|
        source.generate(stream_seed(s, Stream::Teams)).unwrap())
}

fn opening(me: SideId, change: bool, prior: &Prior, method: Method) -> (Choice, u32, usize) {
    let mut teams = teams();
    let hidden = &mut teams[me.foe().index()].sets[5];
    if change {
        hidden.item = None;
        hidden.nature = Nature::Bold;
        hidden.moves.swap(0, 2);
        let lead = &mut teams[me.foe().index()].sets[0];
        lead.nature = Nature::Brave;
        lead.moves.swap(1, 2);
    }
    let mut strategy = Strategy::new(teams[me.index()].clone(), prior, method);
    let mut battle = Battle::new(Format::gen9_ou(), teams, BattleOptions::new(Seed::fast(19))).unwrap();
    let renderer = Renderer::new(battle.format(), Perspective::Player(me));
    let mut public = PublicTracker::for_format(battle.format());
    let mut rng = BattleRng::new(Seed::fast(22));
    let mut decide = |battle: &mut Battle| {
        let lines = renderer.log(battle.events());
        for event in battle.drain_events() { public.apply(&event); }
        let own = OwnOverlay::from_request(&battle.request_data(me));
        let shown = pikapro::legal::shown_actions(battle, me, &own.revealed());
        let action = strategy.step(&PlayerView::new(me, &public, &own), lines, &shown, &mut rng).unwrap();
        assert!(shown.is_legal(&action));
        action
    };
    let lead = decide(&mut battle);
    battle.submit(me, lead).unwrap();
    battle.submit(me.foe(), Choice::team(&[0,1,2,3,4,5])).unwrap();
    let choice = decide(&mut battle);
    assert_eq!(strategy.counts.strategic, 1);
    assert_eq!(strategy.counts.forced, 0);
    assert_eq!(strategy.counts.hidden_restriction_present, 0);
    assert_eq!(strategy.counts.search_failure, 0);
    assert_eq!(strategy.counts.particles_survived + strategy.counts.particles_lost, 0);
    if prior.0.is_empty() {
        assert_eq!(strategy.counts.prior_draw_failure, 4);
        assert_eq!(strategy.counts.no_particle, 1);
        assert_eq!(strategy.counts.fallback, 1);
        assert_eq!(strategy.counts.simulations, 0);
    } else {
        assert_eq!(strategy.counts.searched, 1);
        assert!(strategy.counts.simulations > 0);
    }
    (choice, rng.next_u32(), strategy.counts.simulations)
}

#[test]
fn hidden_bench_does_not_change_choices_or_consumption() {
    let prior = Prior::generate(&Teams::gen9ou_sets().unwrap()).unwrap();
    use super::super::tree::Role;
    let empty = Prior(HashMap::new());
    for side in SideId::BOTH {
        let fallback = Method::Epoch(Role::Fallback);
        assert_eq!(opening(side, false, &empty, fallback), opening(side, true, &empty, fallback));
    }
    for method in [Method::Guided, Method::Mixed, Method::Uct, Method::Rescue, Method::Refresh, Method::Reuse, Method::Seeds, Method::Strata,
                   Method::Epoch(Role::Order), Method::Epoch(Role::Prior), Method::Epoch(Role::Rollout),
                   Method::Epoch(Role::Opponent), Method::Epoch(Role::Combined)] {
        for side in SideId::BOTH {
            assert_eq!(opening(side, false, &prior, method), opening(side, true, &prior, method));
        }
    }
}

#[test]
fn refresh_respects_support_and_loss_uses_player_events() {
    let [ours, foe] = teams();
    let prior = Prior(foe.sets.iter().map(|set| (set.species, vec![set.clone()])).collect());
    let battle = Battle::new(Format::gen9_ou(), [ours, foe.clone()], BattleOptions::new(Seed::fast(19))).unwrap();
    let side = SideId::P2;
    let overlay = OwnOverlay::from_request(&battle.request_data(side));
    let mut lines = Renderer::new(battle.format(), Perspective::Player(side)).log(battle.events());
    let predicted = lines.pop().unwrap();
    lines.push("different".into());
    let mut child = Particle { public: PublicTracker::for_format(battle.format()), battle };
    let frame = Frame { lines, overlay, played: None, accepted_seed: Default::default() };
    let mut loss = Loss { request: 1, matched: 0, predicted: String::new(), observed: String::new() };
    loss.compare(&child, &frame);
    assert_eq!(loss.matched, frame.lines.len()-1);
    assert_eq!(loss.predicted, predicted);
    assert_eq!(loss.observed, "different");
    child.observe();
    let own = OwnOverlay::from_request(&child.battle.request_data(SideId::P1));
    let view = PlayerView::new(SideId::P1, &child.public, &own);
    let mut rng = BattleRng::new(Seed::fast(33));
    let mut anchor = prior.draw(&view, &mut rng, None, None).unwrap();
    let mut control = rng.clone();
    prior.draw(&view, &mut rng, Some(&anchor), None).unwrap();
    assert_eq!(rng.next_u32(), control.next_u32());
    let original = anchor.sets[0].moves.clone();
    anchor.sets[0].moves.swap(0, 1);
    let fixed = prior.draw(&view, &mut rng, Some(&anchor), None).unwrap();
    assert_eq!(fixed.sets[0].moves, original);
    assert!(Prior(HashMap::new()).draw(&view, &mut rng, Some(&anchor), None).is_none());
}

#[test]
fn cached_replay_still_requires_exact_history() {
    let pair = teams();
    let mut battle = Battle::new(Format::gen9_ou(), pair.clone(), BattleOptions::new(Seed::fast(1))).unwrap();
    let side = SideId::P1;
    let frame = |battle: &Battle, played| Frame {
        lines: Renderer::new(battle.format(), Perspective::Player(side)).log(battle.events()),
        overlay: OwnOverlay::from_request(&battle.request_data(side)), played,
        accepted_seed: Some(Default::default()),
    };
    let order = Choice::team(&[0,1,2,3,4,5]);
    let last = frame(&battle, Some(order));
    let mut rng = BattleRng::new(Seed::fast(2));
    let root = Particle::start(&pair[0], pair[1].clone(), &last, &mut rng).unwrap();
    battle.drain_events().for_each(drop);
    for seat in SideId::BOTH { battle.submit(seat, order).unwrap(); }
    let mut next = frame(&battle, None);
    let mut counts = Counts::default();
    for _ in 0..2 {
        assert!(root.condition(&last, &next, &mut rng, 1, &mut counts, None).is_some());
    }
    next.lines.push("|unexpected".into());
    assert!(root.condition(&last, &next, &mut rng, 1, &mut counts, None).is_none());
    assert_eq!((counts.reused, counts.reuse_hits, counts.observation_mismatch), (2, 1, 1));
}

#[test]
fn fork_matches_fresh_pikapro_for_every_root_pair() {
    let pair = teams();
    let start = |seed| {
        let mut battle = Battle::new(Format::gen9_ou(), pair.clone(), BattleOptions::new(seed)).unwrap();
        for side in SideId::BOTH {
            battle.submit(side, Choice::team(&[0,1,2,3,4,5])).unwrap();
        }
        let mut public = PublicTracker::for_format(battle.format());
        for e in battle.drain_events() { public.apply(&e); }
        Particle { battle, public }
    };
    let root = start(Seed::fast(7));
    let original = *root.battle.state();
    let [ours, theirs] = SideId::BOTH.map(|s| root.battle.legal_actions(s).joint());
    assert!(ours.iter().any(|c| matches!(c, Choice::Actions(a) if matches!(a[0], SlotAction::Switch(_)))));
    assert!(ours.iter().any(|c| matches!(c, Choice::Actions(a) if matches!(a[0], SlotAction::Move {gimmick: Some(_), ..}))));
    for &a in &ours {
        for &b in &theirs {
            let mut rng = BattleRng::new(Seed::fast(99));
            let mut fork = root.fork(&mut rng);
            let mut direct = start(Seed::fast(7));
            let mut control = direct.battle.fork(fork.battle.seed());
            control.submit(SideId::P1, a).unwrap();
            control.submit(SideId::P2, b).unwrap();
            assert!(fork.advance(SideId::P2, Some(b), Some(a)));
            assert_eq!(control.state(), fork.battle.state());
            assert_eq!(control.events(), fork.battle.events());
            for e in control.drain_events() { direct.public.apply(&e); }
            fork.observe();
            assert_eq!(direct.public, fork.public);
            assert_eq!(*root.battle.state(), original);
        }
    }
}
