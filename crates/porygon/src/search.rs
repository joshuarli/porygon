//! Experimental observation-only attack search. Sample compatible sets,
//! compare simultaneous attacks by their worst expected reply and repeat
//! each exchange until a knockout or the horizon. Other phases and
//! unsupported positions use the heuristic.

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::LazyLock;

use pikapro::{BattleRng, Choice, LegalActions, PokemonSet, Request, Seed, SlotAction,
    data::{SpeciesId, Stat}};
use pikapro_teams::sets::{GEN9, SetData};
use pikapro_validate::{SetInfo, ValidationFormat, Validator};
use pikapro_view::{ItemState, MonView, PlayerView};

use crate::agent::Agent;
use crate::agents::{Heuristic, Strike, active_stat, strike};
use crate::damage::expected_damage_roll;

#[derive(Debug, Clone, Copy)]
pub struct Search {
    pub branch: usize,
    pub horizon: u32,
}

impl Default for Search {
    fn default() -> Self {
        Self { branch: 4, horizon: 2 }
    }
}

static SETS: LazyLock<HashMap<SpeciesId, Vec<SetData>>> = LazyLock::new(|| {
    let validator = Validator::new(ValidationFormat::gen9_ou());
    let mut pool = HashMap::<_, Vec<_>>::new();
    for set in GEN9.iter() {
        let mut candidate = PokemonSet::new(set.species).with_moves(set.moves()).with_ability(set.ability);
        // Showdown accepts a deliberate zero-stat spread with one EV.
        candidate.investment = pikapro::Investment::Evs {
            evs: pikapro::data::Stats::new(1, 0, 0, 0, 0, 0),
            ivs: pikapro::data::Stats::splat(31),
        };
        candidate.item = set.item;
        candidate.tera_type = set.tera_type;
        if validator.check_set(&candidate, &SetInfo::new(&candidate, "", false)).0.is_empty() {
            pool.entry(set.species).or_default().push(set);
        }
    }
    pool
});

fn compatible(foe: &MonView, set: &SetData) -> bool {
    foe.moves.iter().all(|m| set.moves().contains(&m.id))
        && foe.base_ability.known().is_none_or(|id| id == set.ability)
        && foe.own_item.of(foe.item).is_none_or(|id| Some(id) == set.item)
        && (!matches!(foe.item, ItemState::NoItem) || set.item.is_none())
        && foe.tera_type.is_none_or(|ty| Some(ty) == set.tera_type)
}

#[derive(Clone, Copy)]
struct Duel {
    hp: [u32; 2],
    max: [u32; 2],
    speed: [u16; 2],
}

impl Duel {
    fn observed(view: &PlayerView<'_>) -> Option<Self> {
        let me = view.me;
        let foe = view.foe_side().active(0)?.1;
        let max = [active_stat(view, me, Stat::Hp)? as u32, active_stat(view, me.foe(), Stat::Hp)? as u32];
        let hp = [view.own.mons.first()?.hp as u32,
            (max[1] * foe.hp.hp as u32).checked_div(foe.hp.max as u32)?.max(1)];
        let speed = [active_stat(view, me, Stat::Spe)?, active_stat(view, me.foe(), Stat::Spe)?];
        Some(Self { hp, max, speed })
    }

    fn exchange(mut self, attacks: [Strike; 2], horizon: u32, seed: Seed) -> f64 {
        let mut rng = BattleRng::new(seed);
        for _ in 0..horizon {
            let order = |i: usize| (attacks[i].priority, self.speed[i]);
            let first = match order(0).cmp(&order(1)) {
                std::cmp::Ordering::Greater => 0,
                std::cmp::Ordering::Less => 1,
                std::cmp::Ordering::Equal => rng.random(2) as usize,
            };
            for i in [first, 1 - first] {
                let hit = attacks[i];
                let roll = rng.random_range(85, 101);
                if rng.random(100) < u32::from(hit.accuracy) {
                    let damage = expected_damage_roll(&hit.damage, roll);
                    self.hp[1 - i] = self.hp[1 - i].saturating_sub(damage);
                    if self.hp[1 - i] == 0 {
                        return if i == 0 { 1.0 } else { -1.0 };
                    }
                }
            }
        }
        let remaining = |i: usize| self.hp[i] as f64 / self.max[i] as f64;
        remaining(0) - remaining(1)
    }
}

impl Search {
    fn attack(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        self.values(view, legal, rng)?.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|(choice, _)| choice)
    }

    pub(crate) fn values(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Vec<(Choice, f64)>> {
        if legal.request() != Request::Move || !(1..=16).contains(&self.horizon) {
            return None;
        }
        let me = view.me;
        let duel = Duel::observed(view)?;
        let foe = view.foe_side().active(0)?.1;
        let sets: Vec<_> = SETS.get(&foe.species)?.iter().filter(|s| compatible(foe, s)).collect();
        if sets.is_empty() {
            return None;
        }
        let actions: Vec<_> = legal.slot(0).iter().filter_map(|&action| {
            let SlotAction::Move { index, gimmick: None, .. } = action else { return None };
            let hit = strike(view, me, crate::agents::selected_move(view, index)?)?;
            (hit.damage.eff > 0).then_some((Choice::single(action), hit))
        }).take(self.branch).collect();
        if actions.len() < 2 {
            return None;
        }
        let mut scores = vec![0.0; actions.len()];
        for _ in 0..4 {
            let set = rng.sample(&sets);
            let replies: Vec<_> = set.moves().iter().filter_map(|&id| strike(view, me.foe(), id)).collect();
            if replies.is_empty() {
                return None;
            }
            let seeds: [_; 8] = std::array::from_fn(|_| Seed::fast(u64::from(rng.next_u32())));
            for ((_, hit), score) in actions.iter().zip(&mut scores) {
                let mut worst = f64::INFINITY;
                for &reply in &replies {
                    let sum: f64 = seeds.iter().map(|&seed| duel.exchange([*hit, reply], self.horizon, seed)).sum();
                    worst = worst.min(sum);
                }
                *score += worst;
            }
        }
        Some(actions.into_iter().zip(scores).map(|((choice, _), sum)| (choice, sum / 32.0)).collect())
    }
}

impl Agent for Search {
    fn name(&self) -> &str {
        "search-duel-v1"
    }

    fn decide(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        self.attack(view, legal, rng).or_else(|| Heuristic.decide(view, legal, rng))
    }
}
