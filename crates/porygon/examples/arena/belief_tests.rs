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

#[derive(Default)]
struct Posterior {
    covered: usize,
    true_sets: usize,
    tera_loss: f64,
}

impl Posterior {
    fn subset_mean(truth: &Team, initial: &[Team], count: usize) -> (f64, f64) {
        assert!((1..=initial.len()).contains(&count) && initial.len() <= 3);
        let mut scores = Self::default();
        for mask in 1_u8..(1 << initial.len()) {
            if mask.count_ones() as usize != count { continue; }
            let subset: Vec<_> = initial.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, team)| team.clone()).collect();
            scores.score(truth, &subset);
        }
        let n = scores.covered as f64;
        (scores.true_sets as f64 / n, scores.tera_loss / n)
    }

    fn score(&mut self, truth: &Team, teams: &[Team]) {
        use super::super::strata::canonical;
        if teams.is_empty() { return; }
        self.covered += 1;
        let n = teams.len() as f64;
        let dex = Format::gen9_ou().dex;
        let base = |s: &PokemonSet| dex.species(s.species).base_species;
        for actual in &truth.sets {
            let draws: Vec<_> = teams.iter().map(|team|
                team.sets.iter().find(|s| base(s) == base(actual)).expect("preview species")
            ).collect();
            self.true_sets += usize::from(draws.iter().any(|s|
                canonical((*s).clone()) == canonical(actual.clone())));
            let matches = draws.iter().filter(|s| s.tera_type == actual.tera_type).count();
            let equal: usize = draws.iter().map(|s|
                draws.iter().filter(|t| s.tera_type == t.tera_type).count()).sum();
            self.tera_loss += 1. - 2. * matches as f64 / n + equal as f64 / (n*n);
        }
    }

    fn report(&self, phase: &str) {
        let sets = 6*self.covered;
        assert!(sets > 0 && self.true_sets <= sets);
        println!("{phase} covered={} sets={sets} supported={} tera_brier={:.6}",
            self.covered, self.true_sets, self.tera_loss / sets as f64);
    }
}

#[test]
fn posterior_scores_only_covered_roots_and_uses_all_draws() {
    let [truth, _] = teams();
    let mut alternative = truth.clone();
    let lead = &mut alternative.sets[0];
    lead.tera_type = if lead.tera_type.is_some() { None } else { Some(pikapro::data::Type::Fire) };
    let mut stats = Posterior::default();
    stats.score(&truth, &[]);
    stats.score(&truth, &[truth.clone(), alternative.clone()]);
    assert_eq!((stats.covered, stats.true_sets, stats.tera_loss), (1, 6, 0.5));
    let pair = [truth.clone(), alternative.clone()];
    assert_eq!(Posterior::subset_mean(&truth, &pair, 1), (5.5, 1.));
    assert_eq!(Posterior::subset_mean(&truth, &pair, 2), (6., 0.5));
    stats.score(&truth, &[alternative]);
    assert_eq!((stats.covered, stats.true_sets, stats.tera_loss), (2, 11, 2.5));
}

#[test]
#[ignore = "offline calibration over 512 fresh registrations"]
fn condition_through_first_turn() {
    use super::super::tree::policy;
    use porygon::contract::rng_for;
    let source = Teams::gen9ou_sets().unwrap();
    let prior = Prior::generate(&source).unwrap();
    let mut preview = Posterior::default();
    let mut retained = Posterior::default();
    let mut matched = Posterior::default();
    let (mut expected_sets, mut expected_loss, mut loss_squares) = (0., 0., 0.);
    let mut refilled = Posterior::default();
    let mut matched_refill = Posterior::default();
    let (mut refill_search, mut refill_sims) = (0, 0);
    let (mut strategic, mut searched, mut simulations) = (0, 0, 0);
    let me = SideId::P1;
    for seed in 330_956_800..330_957_312 {
        let own = source.generate(stream_seed(seed, Stream::Teams)).unwrap();
        let truth = source.generate(stream_seed(seed ^ porygon::teams::OPPONENT_MASK, Stream::Teams)).unwrap();
        let battle = Battle::new(Format::gen9_ou(), [own.clone(), truth.clone()],
            BattleOptions::new(Seed::fast(stream_seed(seed, Stream::Battle)))).unwrap();
        let renderer = Renderer::new(battle.format(), Perspective::Player(me));
        let mut actual = Particle { public: PublicTracker::for_format(battle.format()), battle };
        let mut agents = [Stream::AgentP1, Stream::AgentP2].map(|s| rng_for(seed, s));
        let mut rng = BattleRng::new(Seed::fast(seed));
        let observe = |p: &mut Particle| {
            let lines = renderer.log(p.battle.events());
            p.observe();
            Frame { lines, overlay: OwnOverlay::from_request(&p.battle.request_data(me)),
                played: None, accepted_seed: Some(Default::default()) }
        };
        let mut last = observe(&mut actual);
        let view = PlayerView::new(me, &actual.public, &last.overlay);
        let mut proposals = Vec::new();
        let mut initial = Vec::new();
        for _ in 0..3 {
            if let Some(team) = prior.draw(&view, &mut rng, None, None)
                && let Some(p) = Particle::start(&own, team.clone(), &last, &mut rng) {
                initial.push(team.clone());
                proposals.push((team, p));
            }
        }
        preview.score(&truth, &initial);
        let mut history = Vec::new();
        let mut counts = Counts::default();
        for _ in 0..porygon::engine::MAX_REQUESTS {
            last.played = policy(&actual, me, &mut agents[0], &Heuristic);
            let reply = policy(&actual, me.foe(), &mut agents[1], &Heuristic);
            assert!(actual.advance(me, last.played, reply));
            let next = observe(&mut actual);
            proposals = proposals.into_iter().filter_map(|(team, p)|
                p.condition(&last, &next, &mut rng, 48, &mut counts, None).map(|child| (team, child))
            ).collect();
            history.push(last);
            last = next;
            if actual.battle.turn() >= 2 { break; }
        }
        assert_eq!(actual.battle.turn(), 2);
        let (mut teams, mut particles): (Vec<_>, Vec<_>) = proposals.into_iter().unzip();
        let survived = teams.len();
        if survived > 0 {
            matched.score(&truth, &initial);
            let (sets, loss) = Posterior::subset_mean(&truth, &initial, survived);
            expected_sets += sets;
            expected_loss += loss;
            let before = retained.tera_loss;
            retained.score(&truth, &teams);
            loss_squares += ((retained.tera_loss - before - loss) / 6.).powi(2);
        }
        history.push(last);
        let last = history.last().unwrap();
        let view = PlayerView::new(me, &actual.public, &last.overlay);
        let mut refill_rng = rng.clone();
        for _ in 0..4 {
            if teams.len() == 3 { break; }
            if let Some(team) = prior.draw(&view, &mut refill_rng, None, None)
                && let Some(start) = Particle::start(&own, team.clone(), &history[0], &mut refill_rng)
                && let Some(p) = history.windows(2).try_fold(start, |p, pair|
                    p.condition(&pair[0], &pair[1], &mut refill_rng, 48, &mut counts, None)) {
                teams.push(team);
                particles.push(p);
            }
        }
        refilled.score(&truth, &teams);
        if survived > 0 { matched_refill.score(&truth, &teams); }
        let shown = pikapro::legal::shown_actions(&actual.battle, me, &last.overlay.revealed());
        if shown.joint().len() < 2 { continue; }
        strategic += 1;
        let base = Heuristic.decide(&view, &shown, &mut rng).unwrap();
        if let Some(choice) = select(&particles[..survived], &view, &shown, base, Method::Seeds, &mut rng.clone(), &mut simulations) {
            assert!(actual.battle.legal_actions(me).is_legal(&choice));
            searched += 1;
        }
        if let Some(choice) = select(&particles, &view, &shown, base, Method::Seeds, &mut rng, &mut refill_sims) {
            assert!(actual.battle.legal_actions(me).is_legal(&choice));
            refill_search += 1;
        }
    }
    preview.report("preview");
    matched.report("matched_preview");
    retained.report("turn_two");
    let n = retained.covered as f64;
    let delta = (retained.tera_loss - expected_loss) / (6.*n);
    let se = ((loss_squares - n*delta*delta) / (n*(n-1.))).sqrt();
    println!("count_matched sets={expected_sets:.3} tera_brier={:.6} delta={delta:.6} se={se:.6}", expected_loss / (6.*n));
    matched_refill.report("matched_refill");
    refilled.report("all_refill");
    println!("refill_search={refill_search} refill_sims={refill_sims}");
    println!("strategic={strategic} searched={searched} simulations={simulations}");
}
