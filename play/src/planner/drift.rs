//! Compares a turn of `turn` with the engine's on taped self-play. It checks nothing.

use std::collections::HashMap;
use std::env;

use pikapro::Battle;
use pikapro::BattleOptions;
use pikapro::BattleRng;
use pikapro::Choice;
use pikapro::Request;
use pikapro::Seed;
use pikapro::SideId;
use pikapro_teams::Mode;
use pikapro_teams::TeamGenerator;
use pikapro_view::HpReport;
use pikapro_view::OwnOverlay;
use pikapro_view::PlayerView;
use pikapro_view::PublicTracker;
use pikapro_view::StatusKind;
use pikapro_view::ViewConfig;

use super::damage::Place;
use super::learn;
use super::net::Net;
use super::playout;
use super::translate;
use super::turn;
use super::turn::Action;
use super::world::FOE;
use super::world::Fighter;
use super::world::MINE;
use super::world::Prior;
use super::world::World;

const ROLLS: u64 = 32;

type Health = [[f32; 6]; 2];

const TRAITS: [&str; 34] = [
    "atk", "def", "spa", "spd", "spe", "item", "sleep", "freeze", "poison", "toxic", "burn", "paralysis", "tera", "fresh",
    "chain", "substitute", "taunt", "recharging", "moved", "seeded", "confused", "drowsy", "hp", "on field", "standing",
    "side tailwind", "side reflect", "side light screen", "side rocks", "side spikes", "side web",
    "field trick room", "field weather", "field terrain",
];

fn traits(world: &World, ids: &[Vec<usize>; 2]) -> [[[f32; 34]; 6]; 2] {
    let flag = |set: bool| f32::from(u8::from(set));
    let mut found = [[[0.0; 34]; 6]; 2];
    for side in [MINE, FOE] {
        let squad = &world.squads[side];
        for (at, (fighter, &id)) in squad.fighters.iter().zip(&ids[side]).enumerate() {
            let on = squad.active.contains(&Some(at as u8)) && fighter.standing();
            let live = fighter.standing();
            let has = |kind| flag(live && fighter.status == kind);
            let shown = |set: bool| flag(on && set);
            let stage = |stat: usize| if on { f32::from(fighter.boosts[stat]) } else { 0.0 };
            let once = |value: u8| if id == 0 { f32::from(value) } else { 0.0 };
            found[side][id] = [
                stage(0), stage(1), stage(2), stage(3), stage(4), flag(live && fighter.item.is_some()),
                has(StatusKind::Sleep), has(StatusKind::Freeze), has(StatusKind::Poison), has(StatusKind::Toxic),
                has(StatusKind::Burn), has(StatusKind::Paralysis), flag(live && fighter.terastallized), shown(fighter.fresh),
                shown(fighter.protect_chain > 0), shown(fighter.substitute > 0.0), shown(fighter.taunt > 0),
                shown(fighter.recharging), shown(fighter.moved), shown(fighter.seeded), shown(fighter.confused),
                shown(fighter.drowsy), (fighter.hp / fighter.max_hp).max(0.0), flag(on), flag(live),
                once(squad.tailwind), once(squad.reflect), once(squad.light_screen), once(u8::from(squad.stealth_rock)),
                once(squad.spikes), once(u8::from(squad.sticky_web)), once(world.trick_room),
                once(if world.weather.is_some() { world.weather_turns } else { 0 }),
                once(if world.terrain.is_some() { world.terrain_turns } else { 0 }),
            ];
        }
    }
    found
}

fn tally(into: &mut [[[f32; 34]; 6]; 2], from: [[[f32; 34]; 6]; 2], weight: f32) {
    for (into, from) in into.iter_mut().flatten().flatten().zip(from.iter().flatten().flatten()) {
        *into += from * weight;
    }
}

/// The position with both teams as they are, and which of a side's Pokémon each fighter is.
fn position(battle: &Battle, tracker: &PublicTracker, prior: &Prior) -> (World, [Vec<usize>; 2]) {
    let mut ids = [vec![], vec![]];
    let [mut world, foe] = SideId::BOTH.map(|side| {
        let own = OwnOverlay::from_request(&battle.request_data(side));
        ids[side.index()] = own.mons.iter().map(|mon| usize::from(mon.id)).collect();
        World::imagine(&PlayerView::new(side, tracker, &own), prior, env::var("PLAY_STRICT").is_ok(), &mut BattleRng::new(Seed::fast(1)))
    });
    world.squads[FOE] = foe.squads[MINE];
    (world, ids)
}

fn health(world: &World, ids: &[Vec<usize>; 2], into: &mut Health) {
    for side in [MINE, FOE] {
        for (fighter, &id) in world.squads[side].fighters.iter().zip(&ids[side]) {
            into[side][id] += (fighter.hp / fighter.max_hp).max(0.0) / ROLLS as f32;
        }
    }
}

struct Case {
    game: u64,
    turn: u16,
    before: f32,
    model: f32,
    engine: f32,
    noise: f32,
    drift: Health,
    traits: [[[f32; 34]; 6]; 2],
    users: Vec<(usize, usize, Fighter, Action)>,
}

fn mean(values: &[f32]) -> (f32, f32) {
    let count = values.len() as f32;
    let mean = values.iter().sum::<f32>() / count;
    (mean, values.iter().map(|value| (value - mean).powi(2)).sum::<f32>() / (count - 1.0) / count)
}

fn cases(line: &str, format: &pikapro::Format, generator: &TeamGenerator, prior: &Prior, net: &Net) -> Vec<Case> {
    let dex = format.dex;
    let mut parts = line.split(" |");
    let game: u64 = parts.next().unwrap().split(' ').next().unwrap().parse().unwrap();
    let mut tapes = [0, 1].map(|_| parts.next().unwrap().split_whitespace().map(|n| n.parse::<usize>().unwrap()).collect::<Vec<_>>().into_iter());
    let teams = [2 * game, 2 * game + 1].map(|seed| generator.team(seed).unwrap());
    let mut battle = Battle::new(format.clone(), teams, BattleOptions::new(Seed::fast(game))).unwrap();
    let mut tracker = PublicTracker::new(ViewConfig::new(format).with_hp(HpReport::Percent));
    for event in battle.drain_events() {
        tracker.apply(&event);
    }
    let mut found = Vec::new();
    while battle.result().is_none() {
        let mut start = None;
        let mut choices = [None, None];
        if SideId::BOTH.iter().all(|&side| matches!(battle.request(side), Request::Move)) {
            start = Some((battle.clone(), tracker, position(&battle, &tracker, prior)));
        }
        let mut joints = [[Action::Pass; 2]; 2];
        for side in SideId::BOTH {
            if battle.is_over() || battle.legal_actions(side).is_waiting() {
                continue;
            }
            let own = OwnOverlay::from_request(&battle.request_data(side));
            let legal = pikapro_rl::env::shown(&battle, &own, &tracker, side);
            let Some(at) = tapes[side.index()].next() else { return found };
            let choice = legal.joint()[at];
            if let (Choice::Actions(actions), Some(_)) = (choice, &start) {
                let view = PlayerView::new(side, &tracker, &own);
                joints[side.index()] = [0, 1].map(|slot| match translate(&view, slot, actions[slot]) {
                    Action::Move { id, target: Some(place), tera } if side == SideId::BOTH[1] => {
                        Action::Move { id, target: Some(Place { side: 1 - place.side, ..place }), tera }
                    }
                    action => action,
                });
                choices[side.index()] = Some(choice);
            }
            if battle.submit(side, choice).is_err() {
                return found;
            }
            for event in battle.drain_events() {
                tracker.apply(&event);
            }
        }
        let (Some((battle, tracker, (world, ids))), [Some(one), Some(two)]) = (start, choices) else { continue };
        let sheet = net.sheet(&world, dex);
        let value = |world: &World| playout::decided(world).unwrap_or_else(|| sheet.chance(world, dex));
        let fresh = |world: &World| playout::decided(world).unwrap_or_else(|| net.sheet(world, dex).chance(world, dex));
        let mut hp = [Health::default(); 2];
        let mut apart = [[[0.0; 34]; 6]; 2];
        let mut values = [vec![], vec![]];
        for roll in 0..ROLLS {
            let mut dice = BattleRng::new(Seed::fast(game * 1000 + roll));
            let mut after = world;
            turn::play(&mut after, dex, joints, &mut dice);
            health(&after, &ids, &mut hp[0]);
            tally(&mut apart, traits(&after, &ids), 1.0 / ROLLS as f32);
            values[0].push(value(&after));

            let (mut fork, mut tracker) = (battle.fork(Seed::fast(game * 1000 + 500 + roll)), tracker);
            fork.submit(SideId::BOTH[0], one).unwrap();
            fork.submit(SideId::BOTH[1], two).unwrap();
            while fork.result().is_none() && SideId::BOTH.iter().any(|&side| matches!(fork.request(side), Request::ForceSwitch { .. })) {
                for side in SideId::BOTH {
                    if fork.is_over() || fork.legal_actions(side).is_waiting() {
                        continue;
                    }
                    let joint = fork.legal_actions(side).joint();
                    let choice = joint[dice.random(joint.len() as u32) as usize];
                    fork.submit(side, choice).unwrap();
                }
            }
            for event in fork.drain_events() {
                tracker.apply(&event);
            }
            let (after, after_ids) = position(&fork, &tracker, prior);
            health(&after, &after_ids, &mut hp[1]);
            tally(&mut apart, traits(&after, &after_ids), -1.0 / ROLLS as f32);
            values[1].push(fork.result().map_or_else(|| fresh(&after), |end| match end.winner {
                Some(side) => f32::from(u8::from(side == SideId::BOTH[0])),
                None => 0.5,
            }));
        }
        let [model, engine] = [mean(&values[0]), mean(&values[1])];
        let mut drift = Health::default();
        for side in [MINE, FOE] {
            for id in 0..6 {
                drift[side][id] = hp[0][side][id] - hp[1][side][id];
            }
        }
        let users = [MINE, FOE].iter().flat_map(|&side| {
            let (world, ids, joints) = (&world, &ids, &joints);
            (0..2).filter_map(move |slot| {
                let fighter = *world.squads[side].at(slot)?;
                let id = ids[side][usize::from(world.squads[side].active[slot]?)];
                Some((side, id, fighter, joints[side][slot]))
            })
        }).collect();
        found.push(Case {
            game, turn: battle.turn(), before: value(&world), model: model.0, engine: engine.0, noise: model.1 + engine.1, drift, traits: apart, users,
        });
    }
    found
}

#[test]
#[ignore = "compares the planner's turns with the engine's, not a check"]
fn drift() {
    let format = learn::format();
    let generator = TeamGenerator::new(&format, Mode::Sets).unwrap();
    let prior = Prior::new(format.dex, learn::generator(&format));
    let net = Net::strategist(format.dex);
    let text = std::fs::read_to_string(learn::dir().join(env::var("PLAY_LEARN_TAPES").unwrap())).unwrap();
    let lines: Vec<&str> = text.lines().take(learn::number("PLAY_LEARN_GAMES", 1000) as usize).collect();
    let cases: Vec<Case> = learn::spread(0, lines.len() as u64, |at| cases(lines[at as usize], &format, &generator, &prior, &net))
        .into_iter().flatten().collect();
    let count = cases.len() as f32;
    let square = |of: &dyn Fn(&Case) -> f32| cases.iter().map(|case| of(case).powi(2)).sum::<f32>() / count;
    let noise = cases.iter().map(|case| case.noise).sum::<f32>() / count;
    println!("{} turns; error {:.4} beyond noise {:.4}; the engine moves the chance by {:.4}",
        cases.len(), (square(&|case| case.model - case.engine) - noise).max(0.0).sqrt(), noise.sqrt(),
        square(&|case| case.engine - case.before).sqrt());
    for (at, name) in TRAITS.iter().enumerate() {
        let all = || cases.iter().flat_map(|case| case.traits.iter().flatten().map(move |row| row[at]));
        println!("trait {name:18} apart {:8.1} of 1000 turns, signed {:+8.1}", all().map(f32::abs).sum::<f32>() / count * 1e3, all().sum::<f32>() / count * 1e3);
        let mut causes: HashMap<String, [f32; 3]> = HashMap::new();
        for case in &cases {
            for (side, id, fighter, action) in &case.users {
                let mut note = |key: String| {
                    let row = causes.entry(key).or_default();
                    row[0] += 1.0;
                    row[1] += case.traits[*side][*id][at];
                    row[2] += (0..6).map(|foe| case.traits[1 - side][foe][at]).sum::<f32>();
                };
                if let Action::Move { id, .. } = action {
                    note(format!("move {}", format.dex.move_(*id).name));
                }
                note(format!("ability {}", format.dex.ability(fighter.ability).name));
                note(format!("item {}", fighter.item.map_or("none", |item| format.dex.item(item).name)));
            }
        }
        for whose in [1, 2] {
            let mut causes: Vec<_> = causes.iter().filter(|(_, row)| row[0] >= 30.0).collect();
            causes.sort_by(|a, b| b.1[whose].abs().total_cmp(&a.1[whose].abs()));
            let shown: Vec<String> = causes.iter().take(7).map(|(key, row)| format!("{key} {:+.2}x{}", row[whose] / row[0], row[0])).collect();
            println!("      {}: {}", ["", "own", "foes"][whose], shown.join(", "));
        }
    }
    let mut by: HashMap<String, Vec<[f32; 3]>> = HashMap::new();
    let name = |action: &Action| match action {
        Action::Move { id, .. } => format!("move {}", format.dex.move_(*id).name),
        Action::Switch(_) => "switch".into(),
        Action::Pass => "pass".into(),
    };
    for case in &cases {
        for (side, id, fighter, action) in &case.users {
            let sign = if *side == MINE { 1.0 } else { -1.0 };
            let foes: f32 = case.drift[1 - side].iter().sum();
            let row = [sign * (case.model - case.engine), case.drift[*side][*id], foes];
            let mut note = |key: String| by.entry(key).or_default().push(row);
            note(name(action));
            note(format!("ability {}", format.dex.ability(fighter.ability).name));
            note(format!("item {}", fighter.item.map_or("none", |item| format.dex.item(item).name)));
            if let Action::Move { tera: true, .. } = action {
                note("tera".into());
            }
        }
    }
    let mut table: Vec<(f32, String)> = by.into_iter().filter(|(_, rows)| rows.len() >= 12).map(|(key, rows)| {
        let [value, own, foes] = [0, 1, 2].map(|at| mean(&rows.iter().map(|row| row[at]).collect::<Vec<_>>()));
        let weight = value.0.abs() * rows.len() as f32;
        (weight, format!("{key:32} n {:5}  chance {:+.3} (t {:+.1})  own hp {:+.3} (t {:+.1})  foes' hp {:+.3} (t {:+.1})", rows.len(),
            value.0, value.0 / value.1.sqrt(), own.0, own.0 / own.1.sqrt(), foes.0, foes.0 / foes.1.sqrt()))
    }).collect();
    table.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, line) in table.iter().take(learn::number("PLAY_LEARN_ROWS", 90) as usize) {
        println!("{line}");
    }
    let mut worst: Vec<&Case> = cases.iter().collect();
    worst.sort_by(|a, b| (b.model - b.engine).abs().total_cmp(&(a.model - a.engine).abs()));
    for case in worst.iter().take(40) {
        println!("game {} turn {}: before {:.2} model {:.2} engine {:.2}", case.game, case.turn, case.before, case.model, case.engine);
        for (side, id, fighter, action) in &case.users {
            println!("    {side}.{id} {} {:.2} hp drift {:+.2} [{} / {}] {}", format.dex.species(fighter.species).name,
                fighter.hp / fighter.max_hp, case.drift[*side][*id], format.dex.ability(fighter.ability).name,
                fighter.item.map_or("none", |item| format.dex.item(item).name), name(action));
        }
    }
}
