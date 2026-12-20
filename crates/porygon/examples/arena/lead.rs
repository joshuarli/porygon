use pikapro::{BattleRng, Choice, LegalActions, Request, data::{MoveCategory, Stat}};
use pikapro_view::PlayerView;
use porygon::{agent::Agent, contract::Fnv1a, exchange::Exchange, shard::hex};

pub type Row = [f64; 16];

pub fn order(i: u8) -> Choice {
    let mut order = [0,1,2,3,4,5];
    order[..=usize::from(i)].rotate_right(1);
    Choice::team(&order)
}

pub fn features(v: &PlayerView<'_>, i: usize) -> Row {
    let dex = v.public.config.dex;
    let mon = &v.own.mons[i];
    let types = dex.species(mon.species).types;
    let mut row = [0.; 16];
    row[0] = f64::from(mon.stats[4])/300.;
    row[1] = f64::from(mon.stats[0].max(mon.stats[2]))/300.;
    row[2] = f64::from(mon.max_hp)/400.;
    row[3] = f64::from(mon.stats[1]+mon.stats[3])/500.;
    for &id in &mon.moves {
        let m = dex.move_(id);
        if m.side_condition.is_some() { row[4] = 1.; }
        if m.self_switch.is_some() { row[5] = 1.; }
        if m.priority > 0 && m.base_power > 0 { row[6] = 1.; }
        if m.boosts.is_some() && m.target == pikapro::data::MoveTarget::User { row[7] = 1.; }
    }
    let speed = |id| dex.species(id).base_stats[Stat::Spe];
    let fastest = v.foe_side().mons.iter().map(|m| speed(m.details_species)).max();
    for foe in &v.foe_side().mons {
        let enemy = dex.species(foe.details_species);
        let fast = f64::from(mon.stats[4]) > 2.*f64::from(enemy.base_stats[Stat::Spe]) + 68.;
        let mut hit = 0_f64;
        for &id in &mon.moves {
            let m = dex.move_(id);
            let (atk, def) = match m.category {
                MoveCategory::Physical => (mon.stats[0], Stat::Def),
                MoveCategory::Special => (mon.stats[2], Stat::SpD),
                MoveCategory::Status => continue,
            };
            let stab = if types.contains(m.ty) { 1.5 } else { 1. };
            let damage = 0.78 * f64::from(m.base_power) * f64::from(atk) * stab
                * f64::from(m.ty.against_set(enemy.types).apply(100)) / 100.
                / (2.*f64::from(enemy.base_stats[def])+36.)
                / (2.*f64::from(enemy.base_stats[Stat::Hp])+141.);
            hit = hit.max(damage.min(1.) * f64::from(m.accuracy.unwrap_or(100))/100.);
        }
        let risk = [Some(enemy.types.primary), enemy.types.secondary].into_iter().flatten()
            .map(|ty| f64::from(ty.against_set(types).apply(100))/100.).fold(0., f64::max);
        for (k,x) in [hit, risk, f64::from(fast), hit * f64::from(fast)].into_iter().enumerate() {
            row[8+k] += x / 6.;
            if Some(speed(foe.details_species)) == fastest { row[12+k] += x; }
        }
    }
    row
}

pub struct Lead {
    base: Exchange,
    weights: Row,
    name: String,
}

impl Lead {
    pub fn new(base: Exchange, weights: Row) -> Self {
        let mut hash = Fnv1a::new();
        hash.write(include_bytes!("lead.rs"));
        hash.write(base.name().as_bytes());
        for x in weights { hash.write(&x.to_be_bytes()); }
        Self { base, weights, name: format!("lead-{}", hex(&hash.digest())) }
    }

    pub fn decode(text: &str) -> Result<Self, String> {
        let (line, model) = text.split_once('\n').ok_or("missing lead model")?;
        let mut fields = line.split_whitespace();
        let id = fields.next().ok_or("missing lead identity")?;
        let mut weights: Row = [0.; 16];
        for w in &mut weights {
            *w = fields.next().ok_or("short lead head")?.parse().map_err(|_| "invalid weight")?;
            if !w.is_finite() || w.abs() > 100. { return Err("invalid lead weight".into()); }
        }
        let model = Self::new(Exchange::decode(model)?, weights);
        if fields.next().is_some() || model.name != id { return Err("lead identity mismatch".into()); }
        Ok(model)
    }
}

impl Agent for Lead {
    fn name(&self) -> &str { &self.name }
    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        if !matches!(legal.request(), Request::TeamPreview { bring: 6 }) || legal.team_len() != 6 {
            return self.base.decide(v, legal, rng);
        }
        let mut best = (f64::NEG_INFINITY, 0);
        for i in 0..6 {
            let score: f64 = features(v,i).iter().zip(self.weights).map(|(x,w)| x*w).sum();
            if score > best.0 { best = (score,i); }
        }
        Some(order(best.1 as u8))
    }
}
