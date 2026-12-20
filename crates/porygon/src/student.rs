//! Action-conditioned imitation from the teacher's player channel.
use pikapro::{BattleRng, Choice, LegalActions, Request, Seed, SlotAction,
    data::{MoveCategory, Stat, Type, TypeSet}, state::SideCondition};
use pikapro_view::PlayerView;
use crate::{agent::Agent, agents::{Features, Heuristic, active_stat, selected_move},
    contract::Fnv1a, shard::hex};

const D: usize = 36;
const H: usize = 16;
pub type Head = [f64; H + D];
type Row = [f64; D];

fn encode(v: &PlayerView<'_>, a: SlotAction) -> Option<Row> {
    let dex = v.public.config.dex;
    let foe = v.me.foe();
    let enemy = v.foe_side().active(0)?.1;
    let target = v.public.types(foe, 0)?;
    let speed = active_stat(v, foe, Stat::Spe)?;
    let fraction = f64::from(enemy.hp.hp) / f64::from(enemy.hp.max.max(1));
    let risk = |types| [Some(target.primary), target.secondary].into_iter().flatten()
        .map(|ty| f64::from(ty.against_set(types).apply(100)) / 100.).fold(0., f64::max);
    let mut x = [0.; D];
    x[0] = 1.;
    let own = v.own.mons.first()?;
    x[1] = f64::from(own.hp)/f64::from(own.max_hp.max(1));
    x[2] = fraction;
    x[3] = v.my_side().standing() as f64 / 6.;
    x[4] = v.foe_side().standing() as f64 / 6.;
    x[12] = risk(v.public.types(v.me, 0).unwrap_or(TypeSet::mono(Type::Normal)));
    x[13] = f64::from(own.stats[4] > speed);
    x[14] = f64::from(v.my_side().slots[0].turns_active == 0);
    x[15] = f64::from(v.foe_side().tera_used);
    let mon = match a {
        SlotAction::Move { index, gimmick, .. } => {
            if let Some(id) = selected_move(v, index) {
                let m = dex.move_(id);
                let Features(f) = Features::new(v, id)?;
                x[5..12].copy_from_slice(&f[5..]);
                x[16] = f64::from(m.priority > 0);
                x[17] = f64::from(m.category == MoveCategory::Status);
                x[18] = f64::from(m.accuracy.unwrap_or(100)) / 100.;
                x[19] = f64::from(m.base_power) / 120.;
                x[20] = f64::from(m.ty.against_set(target).apply(100)) / 100.;
                if gimmick.is_some() {
                    x[21] = 1.;
                    x[22] = f64::from(m.ty == own.tera_type);
                    x[23] = risk(TypeSet::mono(own.tera_type));
                }
            }
            own
        }
        SlotAction::Switch(i) => {
            x[24] = 1.;
            v.own.mons.get(i as usize)?
        }
        SlotAction::Pass => return None,
    };
    let types = dex.species(mon.species).types;
    let defense = mon.terastallized.map_or(types, TypeSet::mono);
    x[25] = f64::from(mon.hp) / f64::from(mon.max_hp.max(1));
    x[26] = risk(defense);
    x[27] = f64::from(mon.stats[4] > speed);
    x[28] = f64::from(mon.stats[4]) / 300.;
    x[29] = f64::from(mon.stats[1]) / 300.;
    x[30] = f64::from(mon.stats[3]) / 300.;
    x[31] = f64::from(v.my_side().condition(SideCondition::StealthRock).layers)
        * f64::from(Type::Rock.against_set(defense).apply(100)) / 100.;
    for &id in &mon.moves {
        let m = dex.move_(id);
        let (atk, def) = match m.category {
            MoveCategory::Physical => (mon.stats[0], Stat::Def),
            MoveCategory::Special => (mon.stats[2], Stat::SpD),
            MoveCategory::Status => continue,
        };
        let stab = if types.contains(m.ty) { 1.5 } else { 1. };
        let dmg = (0.84 * f64::from(m.base_power) * f64::from(atk)
            / f64::from(active_stat(v, foe, def)?.max(1)) + 2.) * stab
            * f64::from(m.ty.against_set(target).apply(100)) / 100.
            / f64::from(active_stat(v, foe, Stat::Hp)?.max(1));
        x[32] = x[32].max(dmg.min(1.5));
        if m.priority > 0 { x[33] = x[33].max(dmg.min(1.)); }
    }
    x[34] = f64::from(x[32] >= fraction && x[27] > 0.);
    x[35] = f64::from(x[33] >= fraction);
    Some(x)
}

pub struct Example {
    rows: Vec<Row>,
    target: Vec<f64>,
}

fn rows(view: &PlayerView<'_>, legal: &LegalActions) -> Option<Vec<Row>> {
    if !matches!(legal.request(), Request::Move | Request::ForceSwitch { .. })
        || legal.slot(0).len() < 2 { return None; }
    legal.slot(0).iter().map(|&a| encode(view, a)).collect()
}

impl Example {
    pub fn new(view: &PlayerView<'_>, legal: &LegalActions, chosen: Choice) -> Option<Self> {
        let rows = rows(view, legal)?;
        let target = legal.slot(0).iter().position(|&a| Choice::single(a) == chosen)?;
        let mut distribution = vec![0.; rows.len()];
        distribution[target] = 1.;
        Some(Self { rows, target: distribution })
    }

    pub fn with_distribution(mut self, probabilities: Vec<f64>) -> Result<Self, String> {
        if probabilities.len() != self.rows.len()
            || probabilities.iter().any(|p| !(0.0..=1.0).contains(p))
            || (probabilities.iter().sum::<f64>() - 1.).abs() > 1e-8 {
            return Err("bad teacher distribution".into());
        }
        self.target = probabilities;
        Ok(self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Student {
    hidden: [Row; H],
    out: [f64; H],
    skip: Row,
    id: String,
}

fn dot<const N: usize>(x: &[f64; N], y: &[f64; N]) -> f64 {
    x.iter().zip(y).map(|(a,b)| a*b).sum()
}

impl Student {
    fn forward(&self, x: &Row) -> ([f64; H], f64) {
        let h = std::array::from_fn(|i| dot(&self.hidden[i], x).tanh());
        (h, dot(&self.out, &h) + dot(&self.skip, x))
    }

    fn train_step(&mut self, sample: &Example, rate: f64) -> f64 {
        let values: Vec<_> = sample.rows.iter().map(|x| self.forward(x)).collect();
        let max = values.iter().map(|v| v.1).fold(f64::NEG_INFINITY, f64::max);
        let sum: f64 = values.iter().map(|v| (v.1-max).exp()).sum();
        let out = self.out;
        for (j, (h, score)) in values.iter().enumerate() {
            let delta = rate * (sample.target[j] - (score-max).exp()/sum);
            for (w,x) in self.skip.iter_mut().zip(sample.rows[j]) { *w += delta*x; }
            for i in 0..H {
                self.out[i] += delta*h[i];
                let g = delta*out[i]*(1.-h[i]*h[i]);
                for (w,x) in self.hidden[i].iter_mut().zip(sample.rows[j]) { *w += g*x; }
            }
        }
        sum.ln() + max - values.iter().zip(&sample.target).map(|(v,p)| v.1*p).sum::<f64>()
    }

    pub fn fit(samples: &mut [Example], nonlinear: bool, corpus: [u8;32]) -> Result<String, String> {
        if samples.is_empty() { return Err("no decisions".into()); }
        let mut rng = BattleRng::new(Seed::fast(1937));
        let mut init = || if nonlinear { (f64::from(rng.next_u32())/4294967296.-0.5)*0.5 } else { 0. };
        let mut net = Self { hidden: std::array::from_fn(|_| std::array::from_fn(|_| init())),
            out: std::array::from_fn(|_| init()), skip: [0.;D], id: String::new() };
        let mut shuffle = BattleRng::new(Seed::fast(4151));
        for epoch in 0..12 {
            for i in (1..samples.len()).rev() {
                samples.swap(i, shuffle.random((i+1) as u32) as usize);
            }
            let rate = 0.025 / (1. + epoch as f64 * 0.4);
            let loss: f64 = samples.iter().map(|s| net.train_step(s, rate)).sum();
            eprintln!("epoch={} nll={:.5}", epoch+1, loss/samples.len() as f64);
        }
        net.serialize(corpus, if nonlinear { "mlp" } else { "linear" })
    }

    pub fn head(&self) -> Head {
        let mut weights = [0.; H + D];
        weights[..H].copy_from_slice(&self.out);
        weights[H..].copy_from_slice(&self.skip);
        weights
    }

    pub fn tuned(&self, weights: Head, provenance: [u8;32]) -> Result<String, String> {
        let mut net = self.clone();
        net.out.copy_from_slice(&weights[..H]);
        net.skip.copy_from_slice(&weights[H..]);
        net.serialize(provenance, "tuned")
    }

    fn serialize(&self, corpus: [u8;32], kind: &str) -> Result<String, String> {
        let mut payload = format!("student-v1 {} {kind}\n", hex(&corpus));
        for w in self.hidden.iter().flatten().chain(&self.out).chain(&self.skip) {
            payload.push_str(&format!("{w}\n"));
        }
        let text = format!("{}\n{payload}", Self::identity(&payload));
        Self::decode(&text)?;
        Ok(text)
    }

    fn identity(payload: &str) -> String {
        let mut digest = Fnv1a::new();
        digest.write(include_bytes!("student.rs"));
        digest.write(payload.as_bytes());
        format!("student-{}", hex(&digest.digest()))
    }

    pub fn decode(text: &str) -> Result<Self, String> {
        let (id, payload) = text.split_once('\n').ok_or("missing student identity")?;
        if Self::identity(payload) != id { return Err("student checksum".into()); }
        let mut lines = payload.lines();
        let header = lines.next().ok_or("missing header")?.split_whitespace().collect::<Vec<_>>();
        if !matches!(header.as_slice(), ["student-v1", hash, "linear" | "mlp" | "tuned"] if hash.len()==64 && hash.bytes().all(|b| b.is_ascii_hexdigit())) {
            return Err("invalid student header".into());
        }
        let mut net = Self { hidden: [[0.;D];H], out:[0.;H], skip:[0.;D], id:id.into() };
        for w in net.hidden.iter_mut().flatten().chain(&mut net.out).chain(&mut net.skip) {
            *w = lines.next().ok_or("short model")?.parse().map_err(|_| "invalid coefficient")?;
            if !w.is_finite() || w.abs() > 100. { return Err("bad weight".into()); }
        }
        if lines.next().is_some() { return Err("trailing data".into()); }
        Ok(net)
    }
}

impl Agent for Student {
    fn name(&self) -> &str { &self.id }
    fn decide(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let Some(xs) = rows(view, legal) else { return Heuristic.decide(view, legal, rng); };
        let mut best = (f64::NEG_INFINITY,0);
        for (i,x) in xs.iter().enumerate() {
            let score = self.forward(x).1;
            if score > best.0 { best = (score,i); }
        }
        Some(Choice::single(legal.slot(0)[best.1]))
    }
}
