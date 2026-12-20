use pikapro::{Choice, LegalActions, Request, SlotAction, legal::SlotActions};

pub fn candidates(legal: &LegalActions, a: Choice, b: Choice) -> Option<LegalActions> {
    if a == b || !matches!(legal.request(), Request::Move) { return None; }
    let mut slots = std::array::from_fn(|_| SlotActions::default());
    let mut bench = 0;
    for choice in [a, b] {
        let &action = legal.slot(0).iter().find(|&&x| Choice::single(x) == choice)?;
        slots[0].push(action);
        if matches!(action, SlotAction::Switch(_)) { bench += 1; }
    }
    Some(LegalActions::from_slots(Request::Move, slots, 1, legal.team_len() as u8, bench))
}

#[test]
fn preserves_candidate_order_and_rejects_unlisted_actions() {
    let mut slots = std::array::from_fn(|_| SlotActions::default());
    for i in 1..4 { slots[0].push(SlotAction::Switch(i)); }
    let legal = LegalActions::from_slots(Request::Move, slots, 1, 6, 3);
    let switch = |i| Choice::single(SlotAction::Switch(i));
    let pair = candidates(&legal, switch(3), switch(1)).unwrap();
    assert_eq!(pair.slot(0), &[SlotAction::Switch(3), SlotAction::Switch(1)]);
    assert!(candidates(&legal, switch(1), switch(1)).is_none());
    assert!(candidates(&legal, switch(1), switch(4)).is_none());
}
