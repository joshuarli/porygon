use pikapro::{Battle, BattleOptions, BattleRng, Choice, Format, Seed, SideId};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};
use porygon::{Teams, agent::Agent, student::{Example, Student}};

#[test]
fn frozen_checkpoints_are_decodable_and_distinct() {
    use porygon::exchange::Exchange;
    let text = include_str!("fixtures/exchange48.txt");
    let exchange = Exchange::decode(text).unwrap();
    assert!(text.starts_with(exchange.name()));
    assert!(Exchange::decode(&text.replacen("0.080", "0.180", 1)).is_err());
    assert!(Exchange::decode(&format!("{text}0")).is_err());
    let parent = Student::decode(include_str!("fixtures/imitation.txt")).unwrap();
    let student = Student::decode(include_str!("fixtures/student32.txt")).unwrap();
    let mixed = Student::decode(include_str!("fixtures/mixed32.txt")).unwrap();
    assert_ne!(parent.head(), student.head());
    assert_ne!(mixed.head(), student.head());
}

#[test]
fn imitate_a_visible_action_and_ignore_hidden_reserves() {
    let source = Teams::gen9ou_sets().unwrap();
    for side in SideId::BOTH {
        let mut decisions = vec![];
        for change in [false, true] {
            let mut teams = [source.generate(100).unwrap(), source.generate(101).unwrap()];
            if change {
                let foe = &mut teams[side.foe().index()];
                foe.sets[5].item = None;
                foe.sets[0].moves.swap(0, 1);
            }
            let mut battle = Battle::new(Format::gen9_ou(), teams, BattleOptions::new(Seed::fast(77))).unwrap();
            for s in SideId::BOTH { battle.submit(s, Choice::team(&[0,1,2,3,4,5])).unwrap(); }
            let mut tracker = PublicTracker::for_format(battle.format());
            for event in battle.drain_events() { tracker.apply(&event); }
            let own = OwnOverlay::from_request(&battle.request_data(side));
            let legal = pikapro::legal::shown_actions(&battle, side, &own.revealed());
            let view = PlayerView::new(side, &tracker, &own);
            let choice = *legal.joint().last().unwrap();
            let mut samples = (0..32).map(|_| Example::new(&view, &legal, choice).unwrap()).collect::<Vec<_>>();
            let text = Student::fit(&mut samples, true, [0;32]).unwrap();
            let model = Student::decode(&text).unwrap();
            assert!(Student::decode(&format!("{text}0")).is_err());
            let mut rng = BattleRng::new(Seed::fast(7));
            let prediction = model.decide(&view, &legal, &mut rng).unwrap();
            let tuned = Student::decode(&model.tuned(model.head(), [1;32]).unwrap()).unwrap();
            assert_ne!(model.name(), tuned.name());
            assert_eq!(tuned.head(), model.head());
            assert_eq!(tuned.decide(&view, &legal, &mut rng.clone()), Some(prediction));
            let mut invalid = tuned.head();
            invalid[0] = f64::NAN;
            assert!(model.tuned(invalid, [1;32]).is_err());
            assert_eq!(prediction, choice);
            let exchange = porygon::exchange::Exchange::decode(include_str!("fixtures/exchange48.txt")).unwrap();
            let ranked = exchange.decide(&view, &legal, &mut rng).unwrap();
            assert!(legal.joint().contains(&ranked));
            decisions.push((text, prediction, ranked, rng.next_u32()));
        }
        assert_eq!(decisions[0], decisions[1]);
    }
}
