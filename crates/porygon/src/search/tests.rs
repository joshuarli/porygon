use super::*;
use pikapro::{Battle, BattleOptions, Format, SideId, data::Nature};
use pikapro_view::{OwnOverlay, PublicTracker};

fn decision(me: SideId, changed: bool) -> (Choice, Choice, Choice, u32) {
    let format = Format::gen9_ou();
    let mut team = pikapro::testing::sample_team(&format);
    let mut foe = team.clone();
    team.sets.swap(0, 2);
    if changed {
        foe.sets[0].item = None;
        foe.sets[0].nature = Nature::Bold;
        foe.sets[0].moves[0] = format.dex.move_by_name("Crunch").unwrap();
        foe.sets[1].item = None;
    }
    let mut teams = [team, foe];
    if me == SideId::P2 {
        teams.swap(0, 1);
    }
    let mut battle = Battle::new(format.clone(), teams, BattleOptions::new(Seed::fast(1))).unwrap();
    let mut tracker = PublicTracker::for_format(&format);
    for side in SideId::BOTH {
        battle.submit(side, Choice::team(&[0, 1, 2, 3, 4, 5])).unwrap();
    }
    tracker.apply_all(battle.events());
    let own = OwnOverlay::from_request(&battle.request_data(me));
    let view = PlayerView::new(me, &tracker, &own);
    let legal = pikapro::legal::shown_actions(&battle, me, &own.revealed());
    let duel = Duel::observed(&view).unwrap();
    assert_eq!(duel.hp[0], u32::from(own.mons[0].hp));
    assert_eq!(duel.speed[0], own.mons[0].stats[4]);
    let mut rng = BattleRng::new(Seed::fast(123));
    let choice = Search::default().attack(&view, &legal, &mut rng).expect("must exercise search");
    assert!(legal.is_legal(&choice));
    let mut fields = include_str!("../../tests/fixtures/epoch64.txt").split_whitespace();
    let identity = fields.next().unwrap();
    let learned = crate::policy::Policy::new(std::array::from_fn(|_| fields.next().unwrap().parse().unwrap()));
    assert_eq!(learned.name(), identity);
    let action = learned.decide(&view, &legal, &mut rng).unwrap();
    assert!(legal.is_legal(&action));
    (choice, Heuristic.decide(&view, &legal, &mut rng).unwrap(), action, rng.next_u32())
}

#[test]
fn hidden_changes_preserve_both_perspectives() {
    let reference = decision(SideId::P1, false);
    for side in SideId::BOTH {
        assert_eq!(reference, decision(side, true));
        assert_eq!(reference, decision(side, false));
    }
}

#[test]
fn search_returns_legal_choice() {
    let format = Format::gen9_singles();
    let team = pikapro::testing::sample_team(&format);
    let mut battle = Battle::new(format.clone(), [team.clone(), team], BattleOptions::new(Seed::fast(1))).unwrap();
    let mut tracker = PublicTracker::for_format(&format);
    let mut rng = BattleRng::new(Seed::fast(2));
    let mut steps = 0;
    while !battle.is_over() && steps < 200 {
        steps += 1;
        for event in battle.drain_events() {
            tracker.apply(&event);
        }
        let pending = SideId::BOTH.map(|side| battle.request(side) != Request::Wait);
        for side in SideId::BOTH.into_iter().filter(|s| pending[s.index()]) {
            let own = OwnOverlay::from_request(&battle.request_data(side));
            let legal = *battle.legal_actions(side);
            let view = PlayerView::new(side, &tracker, &own);
            let choice = Search::default().decide(&view, &legal, &mut rng).unwrap();
            assert!(legal.is_legal(&choice));
            battle.submit(side, choice).unwrap();
        }
    }
    assert!(steps > 0);
}
