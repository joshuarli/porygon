//! Pokémon Champions in Porygon Play: rental and imported teams, team
//! preview, Mega Evolution, and whole battles against each opponent kind.

use std::collections::VecDeque;
use std::time::Duration;

use pikapro::Format;
use pikapro::Regulation;
use pikapro::SideId;
use pikapro_protocol::unpack_team;
use pikapro_validate::ValidationFormat;
use pikapro_validate::Validator;
use porygon_play::agents::AgentKind;
use porygon_play::agents::SeatedAgent;
use porygon_play::seeds::MatchSeed;
use porygon_play::session::Session;
use porygon_play::session::Setup;
use porygon_play::session::Step;
use porygon_play::session::SubmitError;
use porygon_play::teams;

const MD: &str = "gen9championsvgc2026regmd";
const MC_TEAM: &str = "\
Cobalion\nAbility: Justified\nLevel: 50\n- Close Combat\n- Protect\n- Quick Guard\n- Sacred Sword\n\n\
Pikachu\nAbility: Static\nLevel: 50\n- Thunderbolt\n- Protect\n- Fake Out\n- Volt Switch\n\n\
Garchomp\nAbility: Rough Skin\nLevel: 50\n- Earthquake\n- Dragon Claw\n- Protect\n- Swords Dance\n\n\
Snorlax\nAbility: Thick Fat\nLevel: 50\n- Body Slam\n- Crunch\n- Rest\n- Curse\n\n\
Corviknight\nAbility: Pressure\nLevel: 50\n- Brave Bird\n- Iron Head\n- Roost\n- Tailwind\n\n\
Venusaur\nAbility: Overgrow\nLevel: 50\n- Giga Drain\n- Sludge Bomb\n- Protect\n- Sleep Powder\n";

fn legal(format: &Format, packed: &str) -> Result<(), Vec<String>> {
    let sheet = unpack_team(packed, format).expect("a packed team");
    let validator = Validator::new(ValidationFormat::for_format(format).expect("legality rules"));
    validator
        .validate(&sheet.team)
        .map_err(|problems| validator.messages(&problems).into_iter().collect())
}

#[test]
fn rental_teams_are_legal_in_their_regulation() {
    for id in [MD, "gen9championsvgc2026regmc"] {
        let format = Format::by_id(id).expect("a Champions format");
        let generator = teams::rental_generator(&format).expect("a generator");
        for seed in ["sodium,0000000000000001,0000000000000002", "sodium,00000000000000ff,0000000000000001"] {
            let packed = teams::rental_team(&generator, seed).expect("a rental team");
            assert_eq!(legal(&format, &packed), Ok(()), "{id} seed {seed}");
            assert_eq!(unpack_team(&packed, &format).expect("a packed team").team.sets.len(), 6);
        }
    }
}

#[test]
fn imported_teams_are_checked_against_the_regulation() {
    let md = Format::by_id(MD).expect("Reg M-D");
    let mc = Format::by_id("gen9championsvgc2026regmc").expect("Reg M-C");
    assert!(teams::import_validated(&md, MC_TEAM).is_ok(), "Cobalion is legal in Reg M-D: {:?}", teams::import_validated(&md, MC_TEAM));
    let refused = teams::import_validated(&mc, MC_TEAM).expect_err("Cobalion is banned in Reg M-C");
    assert!(refused.contains("Cobalion"), "{refused}");

    let overflow = MC_TEAM.replace("Pikachu\n", "Pikachu\nSPs: 32 Atk / 32 Def / 32 Spe\n");
    let refused = teams::import_validated(&md, &overflow).expect_err("96 Stat Points is too many");
    assert!(refused.contains("legal"), "{refused}");
}

#[test]
fn every_opponent_kind_plays_champions() {
    for agent in AgentKind::ALL {
        assert!(agent.policy(MD, Duration::from_millis(10)).is_ok(), "{}", agent.id());
    }
}

/// Plays one battle between two seated agents; returns whether either chose Mega Evolution.
fn battle(player: AgentKind, foe: AgentKind, seed: u64) -> bool {
    let format = Format::by_id(MD).expect("Reg M-D");
    let generator = teams::rental_generator(&format).expect("a generator");
    let seeds = MatchSeed(seed).battle_seeds();
    let teams = [
        teams::rental_team(&generator, &seeds.teams[0]).expect("a team"),
        teams::rental_team(&generator, &seeds.teams[1]).expect("a team"),
    ];
    let setup = Setup {
        format: MD.into(),
        names: ["You".into(), "Porygon".into()],
        seeds,
        teams: Some(teams),
    };
    let (mut session, first) = Session::start(&setup).expect("a Champions battle");
    let budget = Duration::from_millis(30);
    let mut agents = [
        SeatedAgent::try_new(MD, "You", player.policy(MD, budget).expect("a policy"), 1).expect("a seat"),
        SeatedAgent::try_new(MD, "Porygon", foe.policy(MD, budget).expect("a policy"), 2).expect("a seat"),
    ];
    let mut pending: [VecDeque<String>; 2] = [VecDeque::new(), VecDeque::new()];
    let enqueue = |step: &Step, pending: &mut [VecDeque<String>; 2]| {
        for side in SideId::BOTH {
            pending[side.index()].extend(step.sides[side.index()].lines.iter().cloned());
        }
    };
    enqueue(&first, &mut pending);
    let mut saw_preview = false;
    let mut saw_mega = false;
    for _ in 0..3000 {
        let mut progressed = false;
        for side in SideId::BOTH {
            let index = side.index();
            if pending[index].is_empty() {
                continue;
            }
            let lines: Vec<String> = pending[index].drain(..).collect();
            // Ranked visibility: no open sheets ever reach either channel.
            assert!(!lines.iter().any(|line| line.starts_with("|showteam|")), "teamsheets leaked");
            let Some(choice) = agents[index].read(&lines).unwrap_or_else(|error| panic!("{error}: {:?}", lines.join("\n"))) else {
                continue;
            };
            saw_preview |= choice.starts_with("team ");
            saw_mega |= choice.contains(" mega");
            match session.submit(side, &choice) {
                Ok(step) => enqueue(&step, &mut pending),
                Err(SubmitError::Refused { step, .. }) => enqueue(&step, &mut pending),
                Err(error) => panic!("{choice}: {error}"),
            }
            progressed = true;
        }
        if session.finished().is_some() {
            assert!(saw_preview, "team preview happened");
            return saw_mega;
        }
        assert!(progressed, "the battle is stuck");
    }
    panic!("the battle did not finish");
}

#[test]
fn champions_battles_finish_and_mega_evolution_is_chosen() {
    let mut mega = battle(AgentKind::Heuristic, AgentKind::Heuristic, 42);
    for seed in 43..52 {
        mega |= battle(AgentKind::Random, AgentKind::Heuristic, seed);
    }
    assert!(mega, "someone Mega Evolves in nine battles");
}

#[test]
fn the_searching_opponent_finishes_a_champions_battle() {
    battle(AgentKind::Ace, AgentKind::Heuristic, 7);
    battle(AgentKind::Heuristic, AgentKind::Ace, 8);
}

#[test]
fn the_default_table_starts_a_champions_battle_in_regulation_md() {
    assert_eq!(Regulation::CURRENT, Regulation::MD);
    let config = porygon_play::table::TableConfig {
        format: MD.into(),
        agent: AgentKind::Random,
        budget: Duration::from_millis(1),
        records: std::path::PathBuf::from("unused-champions-test"),
        team: None,
    };
    let _ = std::fs::remove_dir_all(&config.records);
    let table = porygon_play::table::Table::open(config, MatchSeed(3)).expect("the table opens");
    let mut preview = false;
    let mut started = false;
    let mut position = None;
    while !(started && preview) {
        let batch = table.feed().read(position.as_ref(), Duration::from_secs(10));
        assert!(!batch.envelopes.is_empty() && !batch.closed, "the battle reports its start");
        for envelope in &batch.envelopes {
            match &envelope.event {
                porygon_play::contract::ServerEvent::BattleStarted { format, .. } => {
                    started = true;
                    assert_eq!(format.id, MD);
                    assert_eq!(format.active_per_side, 2);
                }
                porygon_play::contract::ServerEvent::Request { payload, .. } => {
                    preview = payload.contains("\"teamPreview\":true");
                }
                _ => {}
            }
        }
        position = Some(batch.position);
    }
    assert!(started && preview, "the first request is team preview");
    table.close();
    let _ = std::fs::remove_dir_all("unused-champions-test");
}
