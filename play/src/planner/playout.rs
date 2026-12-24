//! How both sides are imagined to play, and how good a position is.

use pikapro::BattleRng;
use pikapro::data::Dex;
use pikapro::data::MoveCategory;
use pikapro::data::MoveId;
use pikapro::data::MoveTarget;
use pikapro::data::StatusId;
use pikapro::data::gen9::items as item;
use pikapro::data::gen9::moves as mv;
use pikapro::util::StackVec;
use pikapro_view::StatusKind;

use super::damage;
use super::damage::Place;
use super::turn;
use super::turn::Action;
use super::turn::Joint;
use super::world::FOE;
use super::world::MINE;
use super::world::Squad;
use super::world::World;

/// How strongly imagined play prefers the action it scores best; lower is stricter.
const TEMPERATURE: f32 = 0.12;
const KNOCKOUT: f32 = 0.5;
/// Imagined players Terastallize an attacker on one turn in this many.
const TERA_ODDS: u32 = 6;

#[derive(Clone, Copy, Default)]
struct Scored {
    action: Action,
    score: f32,
}

/// Expected damage already aimed at each place by the partner.
type Planned = [[f32; 2]; 2];

fn attack_score(world: &World, dex: &Dex, from: Place, id: MoveId, target: Option<Place>, planned: &Planned) -> f32 {
    let data = dex.move_(id);
    let places = turn::reached(world, dex, from, id, target);
    let priority = damage::priority(world, from, data, id);
    let Some(user) = world.squads[from.side].at(from.slot) else { return 0.0 };
    if matches!(id, mv::FAKE_OUT | mv::FIRST_IMPRESSION) && !user.opening {
        return 0.0;
    }
    let mut score = 0.0;
    for &at in places.iter() {
        let Some(aimed) = world.squads[at.side].at(at.slot) else { continue };
        if priority > 0 && turn::stops_priority(world, from, at) {
            continue;
        }
        let accuracy = damage::accuracy(world, user, aimed, id, data);
        let dealt = damage::hit(world, dex, from, at, id, places.len() > 1).damage;
        let left = aimed.hp - planned[at.side][at.slot];
        let worth = if left <= 0.0 {
            0.05
        } else {
            let knocked = if dealt >= left { KNOCKOUT + 0.05 * f32::from(priority.max(0)) } else { 0.0 };
            dealt.min(left) / aimed.max_hp + knocked
        };
        if at.side == from.side {
            score -= 1.3 * worth * accuracy;
        } else {
            score += worth * accuracy;
            if id == mv::FAKE_OUT && dealt > 0.0 {
                score += 0.3;
            }
        }
    }
    if data.self_destruct {
        score -= 0.35 + 0.65 * user.hp / user.max_hp;
    }
    score
}

fn support_score(world: &World, dex: &Dex, from: Place, id: MoveId, target: Option<Place>) -> f32 {
    let data = dex.move_(id);
    let squad = &world.squads[from.side];
    let Some(user) = squad.at(from.slot) else { return 0.0 };
    let missing = |fraction: f32| (1.0 - fraction).max(0.0);
    let health = user.hp / user.max_hp;
    if turn::protects(id) {
        return if user.protect_chain == 0 { 0.2 } else { 0.0 };
    }
    if user.taunt > 0 {
        return 0.0;
    }
    match data.side_condition {
        Some("tailwind") => return if squad.tailwind == 0 { 0.6 } else { 0.0 },
        Some("reflect") => return if squad.reflect == 0 { 0.35 } else { 0.0 },
        Some("lightscreen") => return if squad.light_screen == 0 { 0.35 } else { 0.0 },
        Some("auroraveil") => return if squad.reflect == 0 && world.weather.is_some() { 0.5 } else { 0.0 },
        Some("stealthrock") => return if world.squads[1 - from.side].stealth_rock { 0.0 } else { 0.3 },
        Some("stickyweb") => return if world.squads[1 - from.side].sticky_web { 0.0 } else { 0.3 },
        Some("spikes") => return if world.squads[1 - from.side].spikes > 0 { 0.05 } else { 0.25 },
        Some(_) => return 0.1,
        None => {}
    }
    if data.pseudo_weather == Some("trickroom") {
        let speed = |side: usize| (0..world.slots).map(|slot| damage::speed(world, Place { side, slot })).sum::<f32>();
        let slower = speed(from.side) < speed(1 - from.side);
        return if slower == (world.trick_room == 0) { 0.6 } else { 0.0 };
    }
    match id {
        mv::FOLLOW_ME | mv::RAGE_POWDER => return 0.3,
        mv::HELPING_HAND => return 0.25,
        mv::SYNTHESIS | mv::MOONLIGHT | mv::MORNING_SUN | mv::SHORE_UP | mv::STRENGTH_SAP | mv::WISH | mv::REST => {
            return missing(health).min(0.5) * 1.1;
        }
        mv::SUBSTITUTE => return if user.substitute == 0.0 && health > 0.5 { 0.2 } else { 0.0 },
        mv::BELLY_DRUM | mv::FILLET_AWAY | mv::CLANGOROUS_SOUL => {
            return if health > 0.8 { 0.45 } else { 0.0 };
        }
        mv::REVIVAL_BLESSING => {
            return if squad.fighters.iter().any(|fighter| !fighter.standing()) { 0.9 } else { 0.0 };
        }
        _ => {}
    }
    let places = turn::reached(world, dex, from, id, target);
    let mut score = 0.02;
    for &at in places.iter() {
        let Some(aimed) = world.squads[at.side].at(at.slot) else { continue };
        let hostile = at.side != from.side;
        let accuracy = if hostile { damage::accuracy(world, user, aimed, id, data) } else { 1.0 };
        if let Some(share) = data.heal {
            let missing = missing(aimed.hp / aimed.max_hp).min(f32::from(share.numerator) / f32::from(share.denominator));
            score += if hostile { -missing } else { missing * 1.1 };
        }
        let clause = world.strict
            && hostile
            && world.squads[at.side].fighters.iter().any(|fighter| fighter.standing() && fighter.status == StatusKind::Sleep);
        if let Some(status) = data.status.filter(|&status| {
            aimed.status == StatusKind::None && !(clause && status == StatusId::Sleep)
        }) {
            let worth = if status == StatusId::Sleep { 0.55 } else { 0.3 };
            score += if hostile { worth * accuracy } else { -worth };
        }
        if let Some(boosts) = &data.boosts {
            let sum = boosts.stages.iter().map(|&stage| f32::from(stage)).sum::<f32>();
            let room = 1.0 / (1.0 + turn::boost_worth(aimed).abs());
            score += if hostile { -0.1 * sum * accuracy } else { 0.17 * sum * room * (aimed.hp / aimed.max_hp) };
        }
        score += match data.volatile_status {
            Some("taunt") if hostile && aimed.taunt == 0 => 0.15,
            Some("yawn") if hostile && aimed.status == StatusKind::None && !clause => 0.25,
            Some("leechseed") if hostile && !aimed.seeded => 0.2,
            Some("confusion" | "encore" | "disable") if hostile => 0.12,
            _ => 0.0,
        };
    }
    if data.weather.is_some() || data.terrain.is_some() {
        score += 0.15;
    }
    score
}

/// The joint actions of `side` that look best at first sight.
pub fn likely(world: &World, dex: &Dex, side: usize) -> Vec<Joint> {
    let each = [0, 1].map(|slot| {
        let mut found: Vec<Scored> =
            options(world, dex, Place { side, slot }, &Planned::default()).iter().copied().collect();
        if found.is_empty() {
            found.push(Scored::default());
        } else if !found.iter().any(|option| matches!(option.action, Action::Switch(_))) {
            found.extend(switches(&world.squads[side]));
        }
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        found.truncate(8);
        found
    });
    let mut scored: Vec<(Joint, f32)> = Vec::new();
    for a in &each[0] {
        for b in &each[1] {
            if !matches!((a.action, b.action), (Action::Switch(x), Action::Switch(y)) if x == y) {
                scored.push(([a.action, b.action], a.score + b.score));
            }
        }
    }
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut joints: Vec<Joint> = scored.into_iter().take(14).map(|(joint, _)| joint).collect();
    if !world.squads[side].tera_used {
        for at in 0..joints.len().min(8) {
            for slot in 0..2 {
                let mut joint = joints[at];
                if let Action::Move { tera, id, .. } = &mut joint[slot]
                    && dex.move_(*id).category != MoveCategory::Status
                {
                    *tera = true;
                    joints.push(joint);
                }
            }
        }
    }
    if world.champions && !world.squads[side].mega_used {
        for at in 0..joints.len().min(8) {
            for slot in 0..2 {
                let Some(user) = world.squads[side].at(slot) else { continue };
                if !user.can_mega(dex) {
                    continue;
                }
                let mut joint = joints[at];
                if let Action::Move { mega, id, .. } = &mut joint[slot]
                    && dex.move_(*id).category != MoveCategory::Status
                {
                    *mega = true;
                    joints.push(joint);
                }
            }
        }
    }
    joints
}

fn switches(squad: &Squad) -> impl Iterator<Item = Scored> {
    squad.bench().map(|index| Scored { action: Action::Switch(index), score: 0.12 })
}

fn options(world: &World, dex: &Dex, from: Place, planned: &Planned) -> StackVec<Scored, 24> {
    let mut options = StackVec::new();
    let squad = &world.squads[from.side];
    let Some(user) = squad.at(from.slot) else { return options };
    let mut best = 0.0f32;
    for &id in user.moves.iter().filter(|&&id| user.locked.is_none_or(|locked| locked == id)) {
        let data = dex.move_(id);
        if data.category == MoveCategory::Status && user.item == Some(item::ASSAULT_VEST) {
            continue;
        }
        let aims: StackVec<Option<Place>, 3> = {
            let mut aims = StackVec::new();
            match data.target {
                MoveTarget::Normal | MoveTarget::Any | MoveTarget::AdjacentFoe => {
                    for slot in 0..world.slots {
                        let at = Place { side: 1 - from.side, slot };
                        if world.squads[at.side].at(slot).is_some() {
                            aims.push(Some(at));
                        }
                    }
                }
                MoveTarget::AdjacentAllyOrSelf => aims.push(Some(from)),
                _ => aims.push(None),
            }
            aims
        };
        for &target in aims.iter() {
            let score = if data.category == MoveCategory::Status {
                support_score(world, dex, from, id, target)
            } else {
                let aim = attack_score(world, dex, from, id, target, planned);
                if data.self_switch.is_some() { aim + 0.05 } else { aim }
            };
            best = best.max(score);
            options.push(Scored { action: Action::Move { id, target, tera: false, mega: false }, score });
        }
    }
    if options.is_empty() {
        let action = Action::Move { id: mv::STRUGGLE, target: None, tera: false, mega: false };
        options.push(Scored { action, score: 0.0 });
    }
    if best < 0.25 {
        for switch in switches(squad) {
            options.push(switch);
        }
    }
    options
}

fn pick(options: &StackVec<Scored, 24>, rng: &mut BattleRng) -> Action {
    let best = options.iter().fold(f32::MIN, |best, option| best.max(option.score));
    let weight = |option: &Scored| ((option.score - best) / TEMPERATURE).exp();
    let total: f32 = options.iter().map(weight).sum();
    let mut left = rng.random(1 << 20) as f32 / (1 << 20) as f32 * total;
    for option in options.iter() {
        left -= weight(option);
        if left <= 0.0 {
            return option.action;
        }
    }
    options.iter().next().map_or(Action::Pass, |option| option.action)
}

/// Samples what `side` does, its second Pokémon aware of what the first is about to do.
pub fn choose(world: &World, dex: &Dex, side: usize, rng: &mut BattleRng) -> Joint {
    let mut planned = Planned::default();
    let mut joint = [Action::Pass; 2];
    let first = if world.slots == 2 { rng.random(2) as usize } else { 0 };
    for slot in [first, 1 - first].into_iter().take(world.slots) {
        let from = Place { side, slot };
        let options = options(world, dex, from, &planned);
        if options.is_empty() {
            continue;
        }
        let mut action = pick(&options, rng);
        if let (Action::Switch(index), Action::Switch(taken)) = (action, joint[1 - slot])
            && index == taken
        {
            action = Action::Pass;
        }
        if let Action::Move { id, target, tera, mega } = &mut action
            && dex.move_(*id).category != MoveCategory::Status
        {
            let places = turn::reached(world, dex, from, *id, *target);
            for &at in places.iter() {
                planned[at.side][at.slot] += damage::hit(world, dex, from, at, *id, places.len() > 1).damage;
            }
            *tera = !world.champions && !world.squads[side].tera_used && rng.random(TERA_ODDS) == 0;
            *mega = world.champions
                && !world.squads[side].mega_used
                && world.squads[side].at(slot).is_some_and(|user| user.can_mega(dex))
                && rng.random(TERA_ODDS) == 0;
        }
        joint[slot] = action;
    }
    joint
}

fn strength(world: &World, squad: &Squad) -> f32 {
    let team: f32 = squad.fighters.iter().filter(|fighter| fighter.standing()).map(|fighter| {
        let ailment = match fighter.status {
            StatusKind::None => 0.0,
            StatusKind::Sleep | StatusKind::Freeze => 0.2,
            StatusKind::Toxic => 0.12,
            _ => 0.08,
        };
        0.35 + 0.65 * fighter.hp / fighter.max_hp - ailment
    }).sum();
    let active: f32 = (0..world.slots).filter_map(|slot| squad.at(slot)).map(|fighter| {
        0.06 * turn::boost_worth(fighter).clamp(-4.0, 4.0) + if fighter.substitute > 0.0 { 0.1 } else { 0.0 }
    }).sum();
    team + active
        + if squad.tera_used || (world.champions && squad.mega_used) { 0.0 } else { 0.2 }
        + 0.05 * f32::from(squad.tailwind)
        + 0.03 * f32::from(squad.reflect + squad.light_screen)
        - if squad.stealth_rock { 0.1 } else { 0.0 }
        - 0.05 * f32::from(squad.spikes)
}

/// The result for the planner of a battle that is over: 1 for a win.
pub fn decided(world: &World) -> Option<f32> {
    match (world.squads[MINE].beaten(), world.squads[FOE].beaten()) {
        (true, true) => Some(0.5),
        (true, false) => Some(0.0),
        (false, true) => Some(1.0),
        (false, false) => None,
    }
}

/// The planner's estimated chance of winning, from 0 to 1.
pub fn value(world: &World) -> f32 {
    decided(world).unwrap_or_else(|| {
        let lead = strength(world, &world.squads[MINE]) - strength(world, &world.squads[FOE]);
        1.0 / (1.0 + (-lead).exp())
    })
}
