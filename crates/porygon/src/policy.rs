//! Observation-only linear residual over the frozen heuristic's choice.
use pikapro::{BattleRng, Choice, LegalActions, Request, SlotAction,
    data::{MoveCategory, Stat, Type, TypeSet}, state::SideCondition};
use pikapro_view::PlayerView;
use crate::{agent::Agent, agents::{Heuristic, Features, active_stat, selected_move},
    contract::Fnv1a, shard::hex};

pub const DIM: usize = 22;
pub type Weights = [f64; DIM];

pub struct Policy {
    weights: Weights,
    id: String,
}

impl Policy {
    pub fn new(weights: Weights) -> Self {
        let mut h = Fnv1a::new();
        h.write(include_bytes!("policy.rs"));
        for w in weights { h.write(&w.to_be_bytes()); }
        Self { weights, id: format!("linear-{}", hex(&h.digest())) }
    }
}

impl Agent for Policy {
    fn name(&self) -> &str { &self.id }

    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let original = Heuristic.decide(v, legal, rng)?;
        if !matches!(legal.request(), Request::Move | Request::ForceSwitch { .. }) {
            return Some(original);
        }
        let mut best = (f64::NEG_INFINITY, original);
        for &action in legal.slot(0) {
            let choice = Choice::single(action);
            let Some(features) = encode(v, action) else {
                if choice == original { return Some(original); }
                continue;
            };
            let score = self.weights.iter().zip(features).map(|(w, x)| w * x).sum::<f64>()
                + if choice == original { 0.2 } else { 0.0 };
            if score > best.0 { best = (score, choice); }
        }
        Some(best.1)
    }
}

fn encode(v: &PlayerView<'_>, action: SlotAction) -> Option<Weights> {
    let dex = v.public.config.dex;
    let foe = v.me.foe();
    let target = v.public.types(foe, 0)?;
    let enemy = v.foe_side().active(0)?.1;
    let fraction = f64::from(enemy.hp.hp) / f64::from(enemy.hp.max.max(1));
    let speed = active_stat(v, foe, Stat::Spe)?;
    let risk = |types| [Some(target.primary), target.secondary].into_iter().flatten()
        .map(|ty| f64::from(ty.against_set(types).apply(100)) / 100.0).fold(0., f64::max);
    let current = risk(v.public.types(v.me, 0).unwrap_or(TypeSet::mono(Type::Normal)));
    let mut x = [0.; DIM];
    match action {
        SlotAction::Move { index, gimmick, .. } => {
            let id = selected_move(v, index)?;
            let m = dex.move_(id);
            let Features(f) = Features::new(v, id)?;
            x[..7].copy_from_slice(&f[5..]);
            x[7] = if m.priority > 0 { f[5] } else { 0. };
            if gimmick.is_some() {
                let tera = v.own.mons.first()?.tera_type;
                x[8] = 1.;
                x[9] = current - risk(TypeSet::mono(tera));
                x[10] = if m.ty == tera { f[5] } else { 0. };
                x[11] = f[1];
                x[12] = f[3];
            }
        }
        SlotAction::Switch(pos) => {
            let mon = v.own.mons.get(pos as usize)?;
            let types = dex.species(mon.species).types;
            let defensive = mon.terastallized.map_or(types, TypeSet::mono);
            let fast = mon.stats[4] > speed;
            let damage = mon.moves.iter().map(|&id| {
                let m = dex.move_(id);
                let (atk, def) = match m.category {
                    MoveCategory::Physical => (mon.stats[0], Stat::Def),
                    MoveCategory::Special => (mon.stats[2], Stat::SpD),
                    MoveCategory::Status => return 0.,
                };
                let stab = if types.contains(m.ty) { 1.5 } else { 1. };
                let power = f64::from(m.base_power) * f64::from(atk)
                    / f64::from(active_stat(v, foe, def).unwrap_or(1).max(1));
                (0.84 * power + 2.) * stab * f64::from(m.ty.against_set(target).apply(100))
                    * f64::from(m.accuracy.unwrap_or(100)) / 10000.
                    / f64::from(active_stat(v, foe, Stat::Hp).unwrap_or(1).max(1))
            }).fold(0., f64::max).min(1.);
            x[13] = 1.;
            x[14] = f64::from(mon.hp) / f64::from(mon.max_hp.max(1));
            x[15] = risk(defensive);
            x[16] = damage.min(fraction);
            x[17] = if fast { damage.min(fraction) } else { 0. };
            x[18] = if fast && damage >= fraction { 1. } else { 0. };
            x[19] = current;
            x[20] = if v.my_side().slots[0].turns_active == 0 { 1. } else { 0. };
            x[21] = f64::from(v.my_side().condition(SideCondition::StealthRock).layers)
                * f64::from(Type::Rock.against_set(defensive).apply(100)) / 100.;
        }
        SlotAction::Pass => return None,
    }
    Some(x)
}
