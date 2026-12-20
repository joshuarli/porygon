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
//! Knowledge-assisted adds a per-decision bonus learned from prior
//! shards: for each (attacking type, defending type) pair it has seen,
//! the empirical KO rate and damage fraction. It is deliberately
//! small and auditable; the corpus it consumes is experimental and
//! must be re-derived after any engine change.

use pikapro::{
    BattleRng, Choice, LegalActions, Request, SlotAction,
    data::{Effectiveness, MoveCategory, Nature, Stat, Type},
    stats::{apply_stage, calc_stat},
    typing::{effectiveness, move_type, MoveUser},
};
use pikapro_view::{OwnMon, PlayerView};

use crate::agent::Agent;
use crate::damage::{expected_damage, DamageInputs};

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
        "heuristic-v0"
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

/// (attacking type, defending type) -> (seen, kos, damage_sum)
/// aggregated from prior shards by `porygon kb`.
#[derive(Debug, Clone, Default)]
pub struct KnowledgeTable {
    rows: Vec<(u8, u8, u32, u32, u32)>,
}

impl KnowledgeTable {
    pub fn from_rows(rows: Vec<(u8, u8, u32, u32, u32)>) -> Self {
        Self { rows }
    }

    pub fn bonus(&self, attack: Type, defend: Type) -> f64 {
        let Some(&(_, _, seen, kos, damage)) = self
            .rows
            .iter()
            .find(|&&(a, d, _, _, _)| a == attack as u8 && d == defend as u8)
        else {
            return 0.0;
        };
        if seen == 0 {
            return 0.0;
        }
        (kos as f64 / seen as f64) * 20.0 + (damage as f64 / seen as f64) * 10.0
    }
}

/// Heuristic + corpus-learned type matchup bonuses. The table is
/// loaded once at process start by the CLI; empty until a corpus
/// exists, in which case it behaves exactly like `Heuristic`.
#[derive(Debug, Default, Clone)]
pub struct Knowledge {
    pub table: KnowledgeTable,
}

impl Agent for Knowledge {
    fn name(&self) -> &str {
        "knowledge-v0"
    }
    fn decide(
        &self,
        view: &PlayerView<'_>,
        legal: &LegalActions,
        rng: &mut BattleRng,
    ) -> Option<Choice> {
        decide_inner(view, legal, rng, Some(&self.table))
    }
}

fn decide_inner(
    view: &PlayerView<'_>,
    legal: &LegalActions,
    rng: &mut BattleRng,
    knowledge: Option<&KnowledgeTable>,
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
        Request::ForceSwitch { .. } => {
            // `Switch(n)` indexes the side's *current* team order, which
            // is exactly what `legal.slot(0)` lists — not the overlay's
            // registration order. Score the legal switch-ins only.
            let foe_type = view
                .foe_side()
                .active(0)
                .map(|(_, m)| view.public.config.dex.species(m.species).types.primary);
            let mut best: Option<(i32, SlotAction)> = None;
            for action in legal.slot(0) {
                if let SlotAction::Switch(pos) = *action {
                    // The overlay is in current team order, so `pos`
                    // indexes it directly.
                    let Some(mon) = view.own.mons.get(pos as usize).copied() else { continue };
                    let score: i32 = match foe_type {
                        Some(ft) => {
                            let ty = view.public.config.dex.species(mon.species).types.primary;
                            match ft.against(ty) {
                                Effectiveness::Immune => 3,
                                Effectiveness::Exp(n) => -(n as i32),
                            }
                        }
                        None => 0,
                    };
                    if best.is_none_or(|(b, _)| score > b) {
                        best = Some((score, *action));
                    }
                }
            }
            best.map(|(_, action)| Choice::single(action))
        }
        Request::Move => {
            let mut best: Option<(f64, Choice)> = None;
            for action in legal.slot(0) {
                if let SlotAction::Move { index, .. } = *action {
                    let Some(mon) = view.own.mons.get(0).copied() else { continue };
                    let Some(&move_id) = mon.moves.get(index as usize) else { continue };
                    let score = score_move(view, &mon, move_id, knowledge);
                    let choice = Choice::single(*action);
                    if best.as_ref().is_none_or(|(b, _)| score > *b) {
                        best = Some((score, choice));
                    }
                }
            }
            match best {
                Some((_, choice)) => Some(choice),
                None => {
                    let joint = legal.joint();
                    (!joint.is_empty()).then(|| joint[rng.random(joint.len() as u32) as usize])
                }
            }
        }
        Request::Wait => None,
    }
}

fn score_move(
    view: &PlayerView<'_>,
    mon: &OwnMon,
    move_id: pikapro::data::MoveId,
    knowledge: Option<&KnowledgeTable>,
) -> f64 {
    let dex = view.public.config.dex;
    let data = dex.move_(move_id);
    if data.category == MoveCategory::Status || data.base_power == 0 {
        // Status moves: value healing by own HP need; everything else
        // is a small constant. Exact modelling is a later slice.
        let hp_frac = mon.hp as f64 / mon.max_hp.max(1) as f64;
        let heal = if matches!(
            data.name,
            "Recover" | "Roost" | "Slack Off" | "Moonlight" | "Heal Order" | "Wish"
        ) {
            (1.0 - hp_frac) * 40.0
        } else {
            2.0
        };
        return heal;
    }
    let Some(foe_types) = view.public.types(view.me.foe(), 0) else {
        return 1.0;
    };
    let eff = effectiveness(
        move_id,
        data.ty,
        [Some(foe_types.primary), foe_types.secondary, None],
        false,
    );
    if eff == Effectiveness::Immune {
        return 0.0;
    }
    let user = MoveUser::new(dex, mon.species);
    let mt = move_type(dex, move_id, &user).unwrap_or(data.ty);
    // `OwnMon::stats` is [u16; 5] in Attack, Defense, SpA, SpD, Spe
    // order (see pikapro-view overlay docs).
    let (atk_stat, def_stat) = match data.category {
        MoveCategory::Physical => (mon.stats[0], foe_def_stat(view, Stat::Def)),
        MoveCategory::Special => (mon.stats[2], foe_def_stat(view, Stat::SpD)),
        MoveCategory::Status => return 2.0,
    };
    let mut score = expected_damage(&DamageInputs {
        level: mon.level as u32,
        base_power: data.base_power as u32,
        atk: atk_stat as u32,
        def: def_stat.max(1) as u32,
        stab: if dex.species(mon.species).types.contains(data.ty) { 150 } else { 100 },
        eff: eff_multiplier(eff),
        burn: mon.status == pikapro_view::StatusKind::Burn
            && data.category == MoveCategory::Physical,
        critical: false,
        random: 100,
        other: 100,
    }) as f64;
    if let Some(table) = knowledge {
        score += table.bonus(mt, foe_types.primary);
    }
    score
}

fn eff_multiplier(eff: Effectiveness) -> u32 {
    match eff {
        Effectiveness::Immune => 0,
        Effectiveness::Exp(n) if n >= 0 => 1u32 << n,
        Effectiveness::Exp(n) => 1u32 << (-n),
    }
}

fn foe_def_stat(view: &PlayerView<'_>, stat: Stat) -> u16 {
    // Observation-only estimate: base stat at the foe's level, neutral
    // nature, no investment, with the foe's observed boost applied.
    let Some((_, foe)) = view.foe_side().active(0) else {
        return 100;
    };
    let dex = view.public.config.dex;
    let base = dex.species(foe.species).base_stats[stat];
    let boosted = view
        .public
        .side(view.me.foe())
        .slots
        .first()
        .map(|s| s.boosts[stat as usize])
        .unwrap_or(0);
    apply_stage(calc_stat(stat, base, 31, 0, foe.level.max(1), Nature::Hardy), boosted)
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
            tracker.apply_all(battle.events());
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
