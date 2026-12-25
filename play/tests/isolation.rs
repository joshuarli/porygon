//! What the player's channel may reveal about the other side.

use std::sync::Arc;

use pikapro::SideId;
use pikapro_rl::policy::RandomPolicy;
use porygon_play::agents::SeatedAgent;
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

const CHAMPIONS_PLAYER: &str = "\
Pikachu\nAbility: Static\nLevel: 50\n- Thunderbolt\n- Protect\n- Fake Out\n- Volt Switch\n\n\
Garchomp\nAbility: Rough Skin\nLevel: 50\n- Earthquake\n- Dragon Claw\n- Protect\n- Swords Dance\n\n\
Snorlax\nAbility: Thick Fat\nLevel: 50\n- Body Slam\n- Crunch\n- Rest\n- Curse\n\n\
Corviknight\nAbility: Pressure\nLevel: 50\n- Brave Bird\n- Iron Head\n- Roost\n- Tailwind\n\n\
Venusaur\nAbility: Overgrow\nLevel: 50\n- Giga Drain\n- Sludge Bomb\n- Protect\n- Sleep Powder\n\n\
Cobalion\nAbility: Justified\nLevel: 50\n- Close Combat\n- Protect\n- Quick Guard\n- Sacred Sword\n";
const CHAMPIONS_FOE: &str = "\
Pikachu @ Focus Sash\nAbility: Static\nLevel: 50\nSPs: 32 Spe / 32 SpA / 2 HP\n- Thunderbolt\n- Protect\n- Fake Out\n- Volt Switch\n\n\
Garchomp @ Life Orb\nAbility: Rough Skin\nLevel: 50\nSPs: 32 Atk / 32 Spe / 2 HP\n- Earthquake\n- Dragon Claw\n- Protect\n- Swords Dance\n\n\
Snorlax\nAbility: Thick Fat\nLevel: 50\n- Body Slam\n- Crunch\n- Rest\n- Curse\n\n\
Corviknight\nAbility: Pressure\nLevel: 50\n- Brave Bird\n- Iron Head\n- Roost\n- Tailwind\n\n\
Venusaur\nAbility: Overgrow\nLevel: 50\n- Giga Drain\n- Sludge Bomb\n- Protect\n- Sleep Powder\n\n\
Cobalion\nAbility: Justified\nLevel: 50\n- Close Combat\n- Protect\n- Quick Guard\n- Sacred Sword\n";
/// The same species in the same order, with other unused moves, items and Stat Points.
const CHAMPIONS_FOE_OTHER_SETS: &str = "\
Pikachu @ Light Ball\nAbility: Lightning Rod\nLevel: 50\nSPs: 32 Spe / 32 Def / 2 HP\nSerious Nature\n- Electroweb\n- Protect\n- Thunder\n- Agility\n\n\
Garchomp @ Rocky Helmet\nAbility: Sand Veil\nLevel: 50\nSPs: 32 Spe / 32 Def / 2 HP\nImpish Nature\n- Dragon Rush\n- Stone Edge\n- Protect\n- Stealth Rock\n\n\
Snorlax @ Leftovers\nAbility: Immunity\nLevel: 50\n- Hammer Arm\n- High Horsepower\n- Rest\n- Sleep Talk\n\n\
Corviknight @ Occa Berry\nAbility: Mirror Armor\nLevel: 50\n- Drill Peck\n- Body Press\n- Roost\n- Defog\n\n\
Venusaur @ Choice Scarf\nAbility: Chlorophyll\nLevel: 50\n- Weather Ball\n- Earth Power\n- Protect\n- Growth\n\n\
Cobalion @ Focus Sash\nAbility: Justified\nLevel: 50\n- Iron Head\n- Stone Edge\n- Quick Guard\n- Stealth Rock\n";

fn champions_channels(foe_text: &str) -> [Vec<String>; 2] {
    let format = pikapro::Format::champions_vgc();
    let packed = |text: &str| porygon_play::teams::import_validated(&format, text).expect("a legal team");
    let setup = Setup {
        format: "gen9championsvgc2026regmd".into(),
        names: ["You".into(), "Porygon".into()],
        seeds: MatchSeed(4).battle_seeds(),
        teams: Some([packed(CHAMPIONS_PLAYER), packed(foe_text)]),
    };
    let (mut session, first) = Session::start(&setup).expect("a Champions battle");
    let mut channels = [Vec::new(), Vec::new()];
    let mut read = |step: Step| {
        for (channel, side) in channels.iter_mut().zip(step.sides) {
            channel.extend(side.lines.into_iter().filter(|line| !line.starts_with("|t:|")));
        }
    };
    read(first);
    for side in SideId::BOTH {
        read(session.submit(side, "team 1234").expect("a legal preview"));
    }
    for _ in 0..3 {
        let answered = session.submit(SideId::P2, "move 2, move 3").expect("a legal choice");
        assert!(answered.sides[0].lines.is_empty(), "the player learns nothing before choosing");
        read(answered);
        read(session.submit(SideId::P1, "move 2, move 3").expect("a legal choice"));
    }
    channels
}

#[test]
fn champions_hidden_sets_never_reach_the_player() {
    let [player, foe] = champions_channels(CHAMPIONS_FOE);
    let [other_player, other_foe] = champions_channels(CHAMPIONS_FOE_OTHER_SETS);
    assert_ne!(foe, other_foe);
    if player != other_player {
        let at = player.iter().zip(&other_player).position(|(a, b)| a != b).unwrap_or(player.len().min(other_player.len()));
        panic!("channels differ at line {at}: {:?} vs {:?}", player.get(at), other_player.get(at));
    }
    assert!(player.iter().any(|line| line.starts_with("|turn|4")));
    for line in player.iter().chain(&other_player) {
        assert!(!line.starts_with("|showteam|"), "no open team sheets in ranked play: {line}");
    }
}

#[test]
fn unrevealed_differences_never_reach_the_player() {
    let [player, foe] = channels(FOE);
    let [other_player, other_foe] = channels(DISGUISED_FOE);
    assert_ne!(foe, other_foe);
    assert_eq!(player, other_player);
    assert!(player.iter().any(|line| line.starts_with("|turn|4")));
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
