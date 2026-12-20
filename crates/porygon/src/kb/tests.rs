use super::*;
use pikapro::{event::Actor, state::{Position, Status}};

#[test]
fn execution_and_lethal_source_follow_identity() {
    let format = Format::gen9_ou();
    let team = pikapro::testing::sample_team(&format);
    let actor = |side, id| Actor {
        pos: Position::new(side, 0), species: team.sets[id as usize].species, id, active: true,
    };
    let user = actor(SideId::P1, 0);
    let target = actor(SideId::P2, 1);
    let replaced = actor(SideId::P2, 0);
    let id = team.sets[0].moves[0];
    let mut events = Attribution::default();
    let mut totals = Evidence::default();
    events.pending[0] = Some((user.id, id));
    let attack = BattleEvent::Move { user, move_id: id, target: Some(target), from: None };
    events.observe(&attack, &mut totals);
    let hit = |target, hp, source| BattleEvent::Damage {
        target, hp, max_hp: 100, status: Status::None, source,
    };
    events.observe(&hit(replaced, 0, DamageSource::Move), &mut totals);
    events.observe(&hit(target, 1, DamageSource::Move), &mut totals);
    events.observe(&hit(target, 0, DamageSource::Status(Status::Burn)), &mut totals);
    events.observe(&BattleEvent::Faint { actor: target }, &mut totals);
    assert_eq!((totals.direct_hits, totals.indirect_hits, totals.unattributed_hits), (1, 1, 1));
    assert_eq!((totals.direct_faints, totals.other_faints), (0, 1));
    events.pending[0] = Some((user.id, team.sets[0].moves[1]));
    events.observe(&attack, &mut totals);
    events.observe(&hit(target, 0, DamageSource::Move), &mut totals);
    events.observe(&BattleEvent::Faint { actor: target }, &mut totals);
    assert_eq!((totals.executed, totals.matched, totals.direct_faints), (2, 1, 1));
}

#[test]
fn interrupted_sequence_does_not_assign_late_hits_to_replacements() {
    let team = pikapro::testing::sample_team(&Format::gen9_ou());
    let actor = |side, id| Actor {
        pos: Position::new(side, 0), species: team.sets[id as usize].species, id, active: true,
    };
    let user = actor(SideId::P1, 0);
    let target = actor(SideId::P2, 0);
    let replacement = actor(SideId::P2, 1);
    let move_id = team.sets[0].moves[0];
    let mut events = Attribution::default();
    let mut totals = Evidence::default();
    events.pending[0] = Some((user.id, move_id));
    events.selected[0] = Some(7);
    events.observe(&BattleEvent::Move { user, move_id, target: Some(target), from: None }, &mut totals);
    let damage = |target, hp, source| BattleEvent::Damage { target, hp, max_hp: 100, status: Status::None, source };
    for hp in [70, 40] {
        events.observe(&damage(target, hp, DamageSource::Move), &mut totals);
        assert_eq!(events.executing, Some(7));
    }
    events.observe(&damage(user, 90, DamageSource::MoveRecoil), &mut totals);
    events.observe(&BattleEvent::Switch {
        actor: replacement, team_index: 1, level: 100, hp: 100, max_hp: 100,
        status: Status::None, tera: None, from: None, shown: None, gender: Default::default(),
    }, &mut totals);
    events.observe(&damage(replacement, 80, DamageSource::Move), &mut totals);
    events.observe(&BattleEvent::Turn { turn: 2 }, &mut totals);
    assert_eq!(events.executing, None);
    events.observe(&damage(replacement, 0, DamageSource::Move), &mut totals);
    events.observe(&BattleEvent::Faint { actor: replacement }, &mut totals);
    assert_eq!((totals.matched, totals.executed), (1, 1));
    assert_eq!((totals.direct_hits, totals.indirect_hits, totals.unattributed_hits), (2, 1, 2));
    assert_eq!((totals.direct_faints, totals.other_faints), (0, 1));
}

#[test]
fn contextual_update_and_schema_rejection() {
    let mut model = Model::default();
    let mut features = Features([0.0; WIDTH]);
    features.0[6] = 1.0;
    model.update(features, 1.0);
    assert!(model.value(&features) > 0.5);
    assert_eq!(model.value(&Features([0.0; WIDTH])), 0.5);
    assert!(Model::decode(b"{\"rows\":[]}").is_err());
    assert!(Model::decode(b"porygon-value-1 old").is_err());
}

#[test]
fn position_bias_cancels_and_correction_respects_remaining_hp() {
    let mut model = Model::default();
    model.weights[0] = 4.0;
    let mut features = Features([0.0; WIDTH]);
    features.0[0] = 1.0;
    features.0[2] = 0.25;
    features.0[5] = 0.125;
    assert_eq!(model.adjustment(&features, MoveId(1)), 0.0);
    model.residuals.insert(MoveId(1), 0.5);
    assert_eq!(model.adjustment(&features, MoveId(1)), 12.5);
    assert_eq!(model.adjustment(&features, MoveId(2)), 0.0);
    model.residuals.insert(MoveId(1), -0.5);
    assert_eq!(model.adjustment(&features, MoveId(1)), -12.5);
}

#[test]
fn empty_dir_cannot_produce_a_model() {
    let dir = std::env::temp_dir().join(format!("porygon-kb-empty-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    assert!(train(&dir, "sets", &mut Vec::new()).is_err());
    std::fs::remove_dir(dir).unwrap();
}
