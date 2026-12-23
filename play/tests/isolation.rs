//! What the player's channel may reveal about the other side.

use std::sync::Arc;

use pikapro::SideId;
use pikapro_rl::policy::RandomPolicy;
use porygon_play::agents::SeatedAgent;
use porygon_play::record::BattleRecord;
use porygon_play::record::Engine;
use porygon_play::record::Opponent;
use porygon_play::record::POPULATION;
use porygon_play::record::RecordedDecision;
use porygon_play::record::RecordedOutcome;
use porygon_play::record::ReplayStatus;
use porygon_play::record::SCHEMA;
use porygon_play::record::Seeds;
use porygon_play::record::Side;
use porygon_play::review::Reviewed;
use porygon_play::review::Reviewer;
use porygon_play::seeds::MatchSeed;
use porygon_play::session::Session;
use porygon_play::session::Setup;
use porygon_play::session::Step;

const DOUBLES: &str = "gen9doublescustomgame@@@!Team Preview";
const PLAYER: &str = "Snorlax||leftovers|thickfat|bodyslam,crunch,rest,curse|Careful|252,,4,,252,||||50|]\
    Blissey||leftovers|naturalcure|seismictoss,softboiled,protect,helpinghand|Bold|252,,252,,4,||||50|]\
    Garchomp||lifeorb|roughskin|dragonclaw,protect,earthquake,rockslide|Jolly|,252,4,,,252||||50|";
const FOE: &str = "Milotic||leftovers|marvelscale|icywind,recover,protect,scald|Bold|252,,252,,4,||||50|]\
    Clefable||sitrusberry|unaware|moonblast,protect,softboiled,followme|Bold|252,,252,,4,||||50|]\
    Dragonite||lumberry|innerfocus|dragonclaw,protect,roost,tailwind|Adamant|252,252,,,4,||||50|";
/// The same visible actives, with other unused moves, Tera types and reserves.
const DISGUISED_FOE: &str = "Milotic||leftovers|marvelscale|icywind,haze,mirrorcoat,hypnosis|Bold|252,,252,,4,||||50|,,,,,Steel]\
    Clefable||sitrusberry|unaware|moonblast,encore,thunderwave,wish|Bold|252,,252,,4,||||50|,,,,,Fire]\
    Tyranitar||assaultvest|sandstream|rockslide,crunch,lowkick,protect|Adamant|252,252,,,4,||||50|";

fn setup(foe: &str) -> Setup {
    Setup {
        format: DOUBLES.into(),
        names: ["You".into(), "Porygon".into()],
        seeds: MatchSeed(4).battle_seeds(),
        teams: Some([PLAYER.into(), foe.into()]),
    }
}

/// Each side's channel over three turns in which only visible things happen.
fn channels(foe: &str) -> [Vec<String>; 2] {
    let (mut session, first) = Session::start(&setup(foe)).expect("a battle");
    let mut channels = [Vec::new(), Vec::new()];
    let mut read = |step: Step| {
        for (channel, side) in channels.iter_mut().zip(step.sides) {
            channel.extend(side.lines.into_iter().filter(|line| !line.starts_with("|t:|")));
        }
    };
    read(first);
    for _ in 0..3 {
        let answered = session.submit(SideId::P2, "move 1, move 1 +2").expect("a legal choice");
        assert!(answered.sides[0].lines.is_empty(), "the player learns nothing before choosing");
        read(answered);
        read(session.submit(SideId::P1, "move 1 +1, move 1 +2").expect("a legal choice"));
    }
    channels
}

#[test]
fn unrevealed_differences_never_reach_the_player() {
    let [player, foe] = channels(FOE);
    let [other_player, other_foe] = channels(DISGUISED_FOE);
    assert_ne!(foe, other_foe);
    assert_eq!(player, other_player);
    assert!(player.iter().any(|line| line.starts_with("|turn|4")));
}

/// What a review says of the player's first turns against `foe`.
fn reviews(foe: &str) -> Vec<Reviewed> {
    let decision = |side, choice: &str| RecordedDecision { request: 0, side, choice: choice.into() };
    let turn = [decision(Side::P2, "move 1, move 1 +2"), decision(Side::P1, "move 1 +1, move 1 +2")];
    let seeds = MatchSeed(4).battle_seeds();
    let record = BattleRecord {
        schema: SCHEMA,
        population: POPULATION.into(),
        battle: "isolation".into(),
        started_unix: 0,
        format: "gen9randomdoublesbattle".into(),
        engine: Engine { pikapro: String::new(), porygon_play: String::new() },
        names: ["You".into(), "Porygon".into()],
        opponent: Opponent { side: Side::P2, agent: "random".into(), budget_ms: None },
        seeds: Seeds {
            match_seed: "4".into(),
            battle: seeds.battle,
            teams: seeds.teams,
            agent: seeds.agent.to_string(),
        },
        teams: Some([PLAYER.into(), foe.into()]),
        decisions: [turn.clone(), turn.clone(), turn].concat(),
        outcome: RecordedOutcome::Draw,
        turns: 3,
        log_digest: String::new(),
        replay: ReplayStatus::Verified,
    };
    Reviewer::new(&record).expect("a reviewer").map(|reviewed| reviewed.expect("a review")).collect()
}

#[test]
fn a_review_does_not_depend_on_what_the_player_never_saw() {
    let reviewed = reviews(FOE);
    assert_eq!(reviewed.len(), 3);
    assert!(reviewed.iter().all(|decision| decision.opinion.is_some()));
    assert_eq!(reviewed, reviews(DISGUISED_FOE));
    assert_ne!(reviewed, reviews(&FOE.replace("Milotic", "Gyarados")), "the given teams are played");
}

#[test]
fn unseen_reserves_and_exact_foe_hp_stay_hidden_in_random_battles() {
    for seed in 0..60 {
        let setup = Setup {
            format: "gen9randomdoublesbattle".into(),
            names: ["You".into(), "Porygon".into()],
            seeds: MatchSeed(seed).battle_seeds(),
            teams: None,
        };
        let (mut session, first) = Session::start(&setup).expect("a battle");
        let mut agents = [0, 1].map(|side| {
            SeatedAgent::try_new(&setup.format, &setup.names[side], Arc::new(RandomPolicy), side as u64)
                .expect("a seat")
        });
        let mut channels = [Vec::new(), Vec::new()];
        let mut pending = first.sides;
        while session.finished().is_none() {
            let mut next = <[porygon_play::session::SideOutput; 2]>::default();
            for side in SideId::BOTH {
                let lines = std::mem::take(&mut pending[side.index()].lines);
                channels[side.index()].extend(lines.iter().cloned());
                if lines.is_empty() {
                    continue;
                }
                let Some(choice) = agents[side.index()].read(&lines).expect("a readable channel") else {
                    continue;
                };
                let sides = match session.submit(side, &choice) {
                    Ok(step) => step.sides,
                    Err(porygon_play::session::SubmitError::Refused { step, .. }) => step.sides,
                    Err(error) => panic!("{choice}: {error}"),
                };
                for (all, new) in next.iter_mut().zip(sides) {
                    all.lines.extend(new.lines);
                }
            }
            for (all, new) in pending.iter_mut().zip(next) {
                all.lines.extend(new.lines);
            }
        }
        channels[0].extend(pending[0].lines.iter().cloned());
        assert_eq!(agents[0].unknown_lines(), &[] as &[String], "seed {seed}");
        let request = channels[1].iter().find(|line| line.starts_with("|request|")).expect("a request");
        let reserves = species(request);
        assert_eq!(reserves.len(), 6);
        let own = species(channels[0].iter().find(|line| line.starts_with("|request|")).expect("a request"));
        for name in reserves {
            let shown = |line: &String| {
                let mut parts = line.split('|').skip(1);
                let kind = parts.next().unwrap_or("");
                let who = parts.next().unwrap_or("");
                matches!(kind, "switch" | "drag" | "replace" | "detailschange" | "-formechange")
                    && who.starts_with("p2")
                    && line.contains(&name)
            };
            if own.contains(&name) || channels[0].iter().any(shown) {
                continue;
            }
            for line in &channels[0] {
                assert!(!line.contains(&name), "seed {seed} leaks {name}: {line}");
            }
        }
        for line in channels[0].iter().filter(|line| line.starts_with("|switch|p2") || line.starts_with("|-damage|p2")) {
            assert!(line.contains("/100") || line.contains("|0 fnt"), "seed {seed} shows exact HP: {line}");
        }
    }
}

fn species(request: &str) -> Vec<String> {
    let request: serde_json::Value =
        serde_json::from_str(request.trim_start_matches("|request|")).expect("request JSON");
    let pokemon = request["side"]["pokemon"].as_array().expect("a team");
    pokemon
        .iter()
        .map(|member| member["details"].as_str().expect("details").split(',').next().unwrap_or("").to_owned())
        .collect()
}
