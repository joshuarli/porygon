//! Agents: random, damage-aware heuristic, and knowledge-assisted.
//!
//! All three take only a `PlayerView` (public tracker + own request)
//! and a `LegalActions` set. No agent reads `BattleState`.
//!
//! The heuristic uses the Gen 9 damage formula directly (see
//! `damage.rs`) plus the observation-only view: own exact stats from
//! the request overlay, foe types/HP-percentage and boosts from the
//! public tracker. Foe stats are estimated from base stats and a
//! default investment, which is an approximation, not a leak — the
//! foe's set is unknown.
//!
//! Knowledge scores candidate actions with a frozen contextual value model.

use pikapro::{
    BattleRng, Choice, LegalActions, Request, SlotAction,
    data::{MoveCategory, MoveId, MoveTarget, Nature, Stat, Type},
    state::SideCondition,
    stats::{apply_stage, calc_stat},
    typing::{effectiveness, move_type, MoveUser},
};
use pikapro_view::{OwnMon, PlayerView};

use crate::agent::Agent;
use crate::damage::{expected_damage_roll, DamageInputs};
use crate::kb::Model;

/// Uniform random legal choice. The frozen baseline for every
/// strength claim.
#[derive(Debug, Default, Clone, Copy)]
pub struct Random;

impl Agent for Random {
    fn name(&self) -> &str {
        "random-v0"
    }
    fn decide(
        &self,
        _view: &PlayerView<'_>,
        legal: &LegalActions,
        rng: &mut BattleRng,
    ) -> Option<Choice> {
        let joint = legal.joint();
        if joint.is_empty() {
            return None;
        }
        Some(joint[rng.random(joint.len() as u32) as usize])
    }
}

/// Damage-aware heuristic. See module docs.
#[derive(Debug, Default, Clone, Copy)]
pub struct Heuristic;

impl Agent for Heuristic {
    fn name(&self) -> &str {
        "heuristic-v2"
    }
    fn decide(
        &self,
        view: &PlayerView<'_>,
        legal: &LegalActions,
        rng: &mut BattleRng,
    ) -> Option<Choice> {
        decide_inner(view, legal, rng, None)
    }
}

impl Agent for Model {
    fn name(&self) -> &str {
        &self.identity
    }

    fn decide(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        decide_inner(view, legal, rng, Some(self))
    }
}

fn decide_inner(
    view: &PlayerView<'_>,
    legal: &LegalActions,
    rng: &mut BattleRng,
    knowledge: Option<&Model>,
) -> Option<Choice> {
    match legal.request() {
        Request::TeamPreview { .. } => {
            // Lead with the fastest own Pokémon; registration order
            // otherwise. Observation-only: `OwnOverlay` carries stats.
            let mut order: Vec<u8> = (0..legal.team_len() as u8).collect();
            let own = view.own;
            order.sort_by_key(|&i| {
                std::cmp::Reverse(own.mons.get(i as usize).map(|m| m.stats[4]).unwrap_or(0))
            });
            Some(Choice::team(&order))
        }
        Request::ForceSwitch { .. } | Request::Move => {
            let forced = legal.request() != Request::Move;
            let mut best: Option<(f64, Choice)> = None;
            for &action in legal.slot(0) {
                let score = match action {
                    SlotAction::Move { index, .. } => {
                        let Some(id) = selected_move(view, index) else { continue };
                        let Some(features) = Features::new(view, id) else { continue };
                        let adjustment = knowledge.map_or(0.0, |model| {
                            if strike(view, view.me, id).is_some_and(|hit| hit.damage.eff == 0) {
                                return 0.0;
                            }
                            model.adjustment(&features, id)
                        });
                        features.score() + adjustment
                    }
                    SlotAction::Switch(pos) => {
                        let mon = view.own.mons.get(pos as usize)?;
                        switch_score(view, mon, forced)
                    }
                    SlotAction::Pass => continue,
                };
                if score.is_finite() && best.is_none_or(|(b, _)| score > b) {
                    best = Some((score, Choice::single(action)));
                }
            }
            best.map(|(_, c)| c).or_else(|| {
                let joint = legal.joint();
                (!joint.is_empty()).then(|| *rng.sample(&joint))
            })
        }
        Request::Wait => None,
    }
}

pub(crate) fn selected_move(view: &PlayerView<'_>, index: u8) -> Option<MoveId> {
    use pikapro_view::OwnMoves;
    match view.own.active[0]?.moves {
        OwnMoves::Moves(moves) => Some(moves.get(index as usize)?.id),
        OwnMoves::Locked(id) => Some(id),
        OwnMoves::Struggle => view.public.config.dex.move_by_name("Struggle"),
        OwnMoves::Recharge => None,
    }
}

fn switch_score(view: &PlayerView<'_>, mon: &OwnMon, forced: bool) -> f64 {
    let dex = view.public.config.dex;
    let types = dex.species(mon.species).types;
    let hp = f64::from(mon.hp) / f64::from(mon.max_hp.max(1));
    let mut score = hp * 20.0;
    if let Some(foe) = view.public.types(view.me.foe(), 0) {
        let risk = |def| [Some(foe.primary), foe.secondary].into_iter().flatten()
            .map(|ty| ty.against_set(def).apply(100)).max().unwrap_or(100) as f64;
        let current = view.public.types(view.me, 0).map_or(100.0, risk);
        let coverage = mon.moves.iter().map(|&id| dex.move_(id))
            .filter(|m| m.category != MoveCategory::Status)
            .map(|m| m.ty.against_set(foe).apply(100)).max().unwrap_or(0);
        score += 0.08 * coverage as f64 - 0.15 * risk(types);
        if !forced {
            if current <= 100.0 || current <= risk(types) || view.my_side().slots[0].turns_active == 0 {
                return f64::NEG_INFINITY;
            }
            score += 0.15 * current - 44.0;
        }
    } else if !forced {
        return f64::NEG_INFINITY;
    }
    if view.my_side().condition(SideCondition::StealthRock).layers > 0 {
        score -= f64::from(Type::Rock.against_set(types).apply(100)) / 8.0;
    }
    score
}

pub(crate) const WIDTH: usize = 12;

#[derive(Clone, Copy)]
pub(crate) struct Features(pub [f64; WIDTH]);

impl Features {
    pub fn new(view: &PlayerView<'_>, id: MoveId) -> Option<Self> {
        let data = view.public.config.dex.move_(id);
        let mon = view.own.mons.first()?;
        let foe = view.foe_side().active(0)?.1;
        let hp = f64::from(mon.hp) / f64::from(mon.max_hp.max(1));
        let target = f64::from(foe.hp.hp) / f64::from(foe.hp.max.max(1));
        let faster = active_stat(view, view.me, Stat::Spe)? > active_stat(view, view.me.foe(), Stat::Spe)?;
        let (mut damage, mut ko, mut quick_ko) = (0.0, 0.0, 0.0);
        if let Some(hit) = strike(view, view.me, id) {
            let max = f64::from(active_stat(view, view.me.foe(), Stat::Hp)?);
            let weight = f64::from(hit.accuracy) / 1600.0;
            for roll in 85..=100 {
                let amount = f64::from(expected_damage_roll(&hit.damage, roll)) / max;
                damage += weight * amount.min(target);
                if amount >= target {
                    ko += weight;
                }
            }
            if hit.priority > 0 || (hit.priority == 0 && faster) {
                quick_ko = ko;
            }
        }
        let heal = data.heal.map_or(0.0, |f| (f64::from(f.numerator) / f64::from(f.denominator)).min(1.0 - hp));
        let status = if data.status.is_some() && foe.status == pikapro_view::StatusKind::None {
            f64::from(data.accuracy.unwrap_or(100)) / 100.0
        } else { 0.0 };
        let setup = data.boosts.filter(|_| data.target == MoveTarget::User)
            .map_or(0.0, |b| if b.stages.iter().zip(view.my_side().slots[0].boosts)
                .any(|(&delta, stage)| delta > 0 && stage < 2) { hp } else { 0.0 });
        let hazard = match data.side_condition {
            Some("stealthrock") => Some((SideCondition::StealthRock, 1)),
            Some("spikes") => Some((SideCondition::Spikes, 3)),
            Some("toxicspikes") => Some((SideCondition::ToxicSpikes, 2)),
            Some("stickyweb") => Some((SideCondition::StickyWeb, 1)),
            _ => None,
        };
        let remaining = f64::from(view.foe_side().standing().saturating_sub(1)) / 5.0;
        let hazard = hazard.map_or(0.0, |(kind, limit)| {
            if view.foe_side().condition(kind).layers < limit { remaining } else { 0.0 }
        });
        let resources = view.own.mons.iter().map(|m| f64::from(m.hp) / f64::from(m.max_hp.max(1))).sum::<f64>() / 6.0;
        Some(Self([1.0, hp, target, resources, remaining, damage, ko, quick_ko, heal, status, setup, hazard]))
    }

    fn score(self) -> f64 {
        let [_, _, _, _, _, damage, ko, quick, heal, status, setup, hazard] = self.0;
        damage * 100.0 + ko * 30.0 + quick * 20.0 + heal * 70.0 + status * 22.0 + setup * 32.0 + hazard * 28.0
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Strike {
    pub damage: DamageInputs,
    pub accuracy: u8,
    pub priority: i8,
}

pub(crate) fn active_stat(view: &PlayerView<'_>, side: pikapro::SideId, stat: Stat) -> Option<u16> {
    let public = view.public.side(side);
    let (_, mon) = public.active(0)?;
    let base = view.public.config.dex.species(mon.species).base_stats[stat];
    let estimate = || calc_stat(stat, base, 31, 0, mon.level.max(1), Nature::Hardy);
    if stat == Stat::Hp {
        return Some(if side == view.me { view.own.mons.first()?.max_hp } else { estimate() });
    }
    let index = stat as usize - 1;
    let value = if side == view.me { view.own.mons.first()?.stats[index] } else { estimate() };
    let boosted = apply_stage(value, public.slots[0].boosts[index]);
    Some(if stat == Stat::Spe && mon.status == pikapro_view::StatusKind::Paralysis {
        (boosted / 2).max(1)
    } else { boosted })
}

pub(crate) fn strike(view: &PlayerView<'_>, side: pikapro::SideId, id: pikapro::data::MoveId) -> Option<Strike> {
    let dex = view.public.config.dex;
    let data = dex.move_(id);
    let (attack, defense) = match data.category {
        MoveCategory::Physical => (Stat::Atk, Stat::Def),
        MoveCategory::Special => (Stat::SpA, Stat::SpD),
        MoveCategory::Status => return None,
    };
    if data.base_power == 0 {
        return None;
    }
    let (_, mon) = view.public.side(side).active(0)?;
    let defender = view.public.side(side.foe());
    let types = view.public.types(side.foe(), 0)?;
    let mut user = MoveUser::new(dex, mon.species);
    user.tera = mon.tera_type;
    let current = view.public.types(side, 0)?;
    user.types = [Some(current.primary), current.secondary, view.public.side(side).slots[0].added_type];
    if side == view.me {
        user.item = Some(view.own.mons.first()?.item);
    }
    let ty = move_type(dex, id, &user).unwrap_or(data.ty);
    let eff = effectiveness(id, ty, [Some(types.primary), types.secondary, defender.slots[0].added_type],
        defender.active(0)?.1.tera_type.is_some());
    let native = dex.species(mon.species).types.contains(ty);
    let stab = match (native, mon.tera_type == Some(ty)) {
        (true, true) => 200,
        (false, false) => 100,
        _ => 150,
    };
    Some(Strike {
        damage: DamageInputs {
            level: mon.level.into(),
            base_power: data.base_power.into(),
            atk: active_stat(view, side, attack)?.into(),
            def: active_stat(view, side.foe(), defense)?.into(),
            stab,
            eff: eff.apply(100),
            burn: mon.status == pikapro_view::StatusKind::Burn && attack == Stat::Atk,
            critical: false,
        },
        accuracy: data.accuracy.unwrap_or(100),
        priority: data.priority,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pikapro::{Battle, BattleOptions, Format, Seed, SideId};

    #[test]
    fn heuristic_returns_legal_choice() {
        let format = Format::gen9_singles();
        let team = pikapro::testing::sample_team(&format);
        let mut battle =
            Battle::new(format.clone(), [team.clone(), team], BattleOptions::new(Seed::fast(1)))
                .unwrap();
        let mut tracker = pikapro_view::PublicTracker::for_format(&format);
        let mut rng = BattleRng::new(Seed::fast(2));
        let mut steps = 0;
        while !battle.is_over() && steps < 200 {
            steps += 1;
            for event in battle.drain_events() {
                tracker.apply(&event);
            }
            for side in SideId::BOTH {
                if battle.request(side) == Request::Wait {
                    continue;
                }
                let own = pikapro_view::OwnOverlay::from_battle(&battle, side);
                let legal = *battle.legal_actions(side);
                let view = pikapro_view::PlayerView::new(side, &tracker, &own);
                let choice = Heuristic.decide(&view, &legal, &mut rng).expect("choice");
                assert!(legal.is_legal(&choice), "heuristic chose illegal {choice:?}");
                battle.submit(side, choice).unwrap();
            }
        }
        assert!(steps > 0);
    }
}
