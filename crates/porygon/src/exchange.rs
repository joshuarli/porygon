//! Learned action ranking with a frozen student prior and approximate exchanges.
use pikapro::{BattleRng, Choice, LegalActions, Request, SlotAction,
    data::{MoveCategory, MoveData, MoveFlags, Stat, Type, TypeSet}};
use pikapro_view::{OwnMon, PlayerView};
use crate::{agent::Agent, agents::{Features, active_stat, selected_move, strike},
    contract::Fnv1a, damage::expected_damage, shard::hex, student::Student};

pub type Weights = [f64; 20];
pub const INITIAL: Weights = [
    0.22, 1., 0.35, 0.25, 0.15, -0.18, 0.36, 0.25, 0.3, 0.25,
    -0.55, 0.22, -0.4, 0.6, 0.25, 0.35, -0.25, 0.18, 0.25, 0.1,
];

pub struct Exchange {
    student: Student,
    weights: Weights,
    name: String,
}

impl Exchange {
    pub fn decode(text: &str) -> Result<Self, String> {
        let (line, model) = text.split_once('\n').ok_or("missing exchange model")?;
        let mut fields = line.split_whitespace();
        let id = fields.next().ok_or("missing exchange identity")?;
        let mut weights = INITIAL;
        for w in &mut weights {
            *w = fields.next().ok_or("short exchange head")?.parse().map_err(|_| "invalid weight")?;
            if !w.is_finite() || w.abs() > 100. { return Err("invalid exchange weight".into()); }
        }
        let net = Self::new(Student::decode(model)?, weights);
        if fields.next().is_some() || net.name != id { return Err("exchange identity mismatch".into()); }
        Ok(net)
    }

    pub fn new(student: Student, weights: Weights) -> Self {
        let mut hash = Fnv1a::new();
        hash.write(include_bytes!("exchange.rs"));
        hash.write(student.name().as_bytes());
        for w in weights { hash.write(&w.to_be_bytes()); }
        Self { student, weights, name: format!("exchange-{}", hex(&hash.digest())) }
    }
}

fn hits(m: &MoveData) -> f64 {
    m.multihit.map_or(1., |(lo,hi)| if lo == hi { f64::from(lo) } else { 3. })
}

fn reliability(m: &MoveData, fresh: bool) -> f64 {
    if (!fresh && matches!(m.name, "Fake Out" | "First Impression"))
        || matches!(m.name, "Dream Eater" | "Belch" | "Last Resort" | "Focus Punch" | "Snore") {
        return 0.;
    }
    let cost = if m.flags.contains(MoveFlags::CHARGE) { 0.5 }
        else if m.flags.contains(MoveFlags::RECHARGE) { 0.75 }
        else if m.self_destruct { 0.45 } else { 1. };
    cost * f64::from(m.accuracy.unwrap_or(100)) / 100.
}

struct Matchup<'a> {
    view: &'a PlayerView<'a>,
    target: TypeSet,
    hp: f64,
    fraction: f64,
    speed: u16,
}

impl Matchup<'_> {
    fn exposure(&self, mon: &OwnMon, types: TypeSet) -> f64 {
        let v = self.view;
        let foe = v.me.foe();
        let damage = |ty: Type, power: f64, physical: bool| {
            let (stat, def) = if physical { (Stat::Atk, mon.stats[1]) } else { (Stat::SpA, mon.stats[3]) };
            let ratio = f64::from(active_stat(v, foe, stat).unwrap_or(1)) / f64::from(def.max(1));
            let stab = if self.target.contains(ty) { 1.5 } else { 1. };
            (0.78 * power * ratio + 2.) * stab * f64::from(ty.against_set(types).apply(100))
                / (100. * f64::from(mon.max_hp.max(1)))
        };
        let mut risk = 0_f64;
        for ty in [Some(self.target.primary), self.target.secondary].into_iter().flatten() {
            risk = risk.max(damage(ty, 75., true)).max(damage(ty, 75., false));
        }
        if let Some((_, enemy)) = v.foe_side().active(0) {
            for revealed in &enemy.moves {
                let m = v.public.config.dex.move_(revealed.id);
                if m.base_power > 0 {
                    risk = risk.max(damage(m.ty, f64::from(m.base_power) * hits(m),
                        m.category == MoveCategory::Physical) * reliability(m, false));
                }
            }
        }
        risk.min(1.5)
    }

    fn features(&self, a: SlotAction, prior: Choice, forced: bool) -> Option<Weights> {
        let v = self.view;
        let dex = v.public.config.dex;
        let mut x = [0.; 20];
        x[0] = f64::from(prior == Choice::single(a));
        match a {
            SlotAction::Move { index, gimmick, .. } => {
                let id = selected_move(v, index)?;
                let m = dex.move_(id);
                let own = v.own.mons.first()?;
                let tera = own.tera_type;
                let boosted = gimmick.is_some();
                let before = self.exposure(own, v.public.types(v.me, 0)?);
                if boosted {
                    x[5] = 1.;
                    x[6] = before - self.exposure(own, TypeSet::mono(tera));
                }
                if let Some(mut hit) = strike(v, v.me, id) {
                    if boosted && tera == m.ty && tera != Type::Stellar {
                        hit.damage.stab = if hit.damage.stab == 150 { 200 } else { 150 };
                    }
                    let fresh = v.my_side().slots[0].turns_active == 0;
                    let p = reliability(m, fresh);
                    let damage = expected_damage(&hit.damage) * hits(m) / self.hp;
                    let fast = m.priority > 0 || (m.priority == 0 && active_stat(v, v.me, Stat::Spe)? > self.speed);
                    x[1] = damage.min(self.fraction) * p;
                    x[2] = p * (0.5 + (damage-self.fraction)*6.).clamp(0., 1.);
                    x[3] = x[2] * f64::from(fast);
                    x[4] = x[1] * f64::from(fast);
                    x[17] = x[1] * f64::from(m.drain.is_some());
                    x[18] = f64::from(fresh && m.name == "Fake Out" && x[1] > 0.);
                    x[19] = x[1] * f64::from(m.self_switch.is_some());
                } else {
                    let Features(f) = Features::new(v, id)?;
                    x[7] = f[8];
                    x[8] = f[9];
                    x[9] = f[10] + f[11];
                }
            }
            SlotAction::Switch(i) => {
                let mon = v.own.mons.get(i as usize)?;
                let types = dex.species(mon.species).types;
                let risk = self.exposure(mon, mon.terastallized.map_or(types, TypeSet::mono));
                let hp = f64::from(mon.hp) / f64::from(mon.max_hp.max(1));
                x[10] = 1.;
                x[11] = hp;
                x[12] = risk;
                x[16] = 1.;
                for &id in &mon.moves {
                    let m = dex.move_(id);
                    let (atk, stat) = match m.category {
                        MoveCategory::Physical => (mon.stats[0], Stat::Def),
                        MoveCategory::Special => (mon.stats[2], Stat::SpD),
                        MoveCategory::Status => continue,
                    };
                    let stab = if types.contains(m.ty) { 1.5 } else { 1. };
                    let power = f64::from(m.base_power) * f64::from(atk) / f64::from(active_stat(v, v.me.foe(), stat)?.max(1));
                    let damage = (0.78 * power + 2.) * hits(m) * stab
                        * f64::from(m.ty.against_set(self.target).apply(100)) / (100. * self.hp);
                    let p = reliability(m, true);
                    let fast = m.priority > 0 || (m.priority == 0 && mon.stats[4] > self.speed);
                    let dealt = damage.min(self.fraction) * p;
                    x[13] = x[13].max(dealt);
                    if fast {
                        x[14] = x[14].max(dealt);
                        x[15] = x[15].max(p * f64::from(damage >= self.fraction));
                    }
                    let incoming = u8::from(!forced) + u8::from(!fast);
                    if risk * f64::from(incoming) < hp && dealt > 0.1 { x[16] = 0.; }
                }
            }
            SlotAction::Pass => return None,
        }
        Some(x)
    }
}

impl Agent for Exchange {
    fn name(&self) -> &str { &self.name }
    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let prior = self.student.decide(v, legal, rng)?;
        let rank = || {
            let foe = v.me.foe();
            let enemy = v.foe_side().active(0)?.1;
            let ctx = Matchup { view: v, target: v.public.types(foe, 0)?,
                hp: f64::from(active_stat(v, foe, Stat::Hp)?.max(1)),
                fraction: f64::from(enemy.hp.hp)/f64::from(enemy.hp.max.max(1)),
                speed: active_stat(v, foe, Stat::Spe)? };
            let mut best = (f64::NEG_INFINITY, prior);
            for &a in legal.slot(0) {
                let row = ctx.features(a, prior, legal.request() != Request::Move)?;
                let score = row.iter().zip(self.weights).map(|(x,w)| x*w).sum();
                if score > best.0 { best = (score, Choice::single(a)); }
            }
            Some(best.1)
        };
        if !matches!(legal.request(), Request::Move | Request::ForceSwitch { .. }) || legal.slot(0).len() < 2 {
            return Some(prior);
        }
        Some(rank().unwrap_or(prior))
    }
}
