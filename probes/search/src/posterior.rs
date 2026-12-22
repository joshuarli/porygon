use super::{BattleRng, C, Investment, ItemId, ItemState, MonView, PlayerView, PokemonSet, Policy,
    Projection, Request, SpeciesId, Stat, StatusKind, Teams, compatible, continuations,
    reanalysis::{self, Dataset}};
use pikapro::stats::{apply_stage, calc_stat};
use pikapro_view::TurnAction;
use std::collections::HashMap;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub(crate) mod support;
pub const COMMAND: &str = "posterior";
pub const HELP: &str = "porygon-search posterior
  Fit a set distribution on the first two archived v7 trials and score the third and v5.
  Prints feature weights and paired prediction errors. Ctrl-C discards the report (130).
  Example: porygon-search posterior
porygon-search support
  Compare registered and displayed prior keys on frozen v9 and v10 games.
  Emits paired coverage, set error and expected sample error. No training.
  Example: porygon-search support > support.tsv";

const TRAIN: [Dataset; 2] = [
    Dataset { directory: "v7-4100", pairs: 128, windows: [340787200,344064000],
        manifest: "839c87cfb0369b40151dac60143f9f4d3fd1dd03080c42b14f8bdf88de3d120d" },
    Dataset { directory: "v7-3550", pairs: 128, windows: [347340800,350617600],
        manifest: "e5fdaf574f1ca8f5151dac60143f9f4d9f146e006235d9203a5f3ebac58c09a1" },
];
const VALIDATE: Dataset = Dataset { directory: "v7-3750", pairs: 128, windows: [353894400,357171200],
    manifest: "e5fdaf574f1ca8f5151dac60143f9f4d9f146e006235d9203f9181ef729dd2e7" };
const REPLICATE: Dataset = Dataset { directory: "v5", pairs: 128, windows: [294912000,298188800],
    manifest: "a3f17369ebda403321fcf9770b79a753c63970814dcc6ae42c0bbebc8afbe443" };

const D: usize = 10;
type Features = [f64; D];
const FIT: Features = [-0.15024004477096806, -2.723216008671453, -0.2966538601065848,
    -1.210133145242979, -2.9173288899151535, -0.577664623139639, 0.09975791790980806,
    -2.3220902156457024, -1.7182551883263084, -0.2990479239839715];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Model { Uniform, Calibrated }

fn key(mut set: PokemonSet) -> PokemonSet {
    set.gender = None;
    set.moves.sort();
    set
}

struct Class {
    set: PokemonSet,
    members: Vec<usize>,
}

pub(super) struct Pool(HashMap<SpeciesId, Vec<Class>>);

impl Pool {
    pub(super) fn new(sets: &HashMap<SpeciesId, Vec<PokemonSet>>) -> Self {
        let mut pool = HashMap::<_, Vec<Class>>::new();
        for (&id, sample) in sets {
            let classes = pool.entry(id).or_default();
            for (i,set) in sample.iter().enumerate() {
                let canonical = key(set.clone());
                if let Some(c) = classes.iter_mut().find(|c| c.set == canonical) {
                    c.members.push(i);
                } else {
                    classes.push(Class { set: canonical, members: vec![i] });
                }
            }
        }
        Self(pool)
    }

    fn candidates(&self, mon: &MonView) -> Vec<&Class> {
        self.0.get(&mon.details_species).into_iter().flatten()
            .filter(|c| compatible(mon, &c.set)).collect()
    }

    pub(super) fn draw(&self, model: Model, v: &PlayerView<'_>, rng: &mut BattleRng) -> Option<usize> {
        let (_, mon) = v.foe_side().active(0)?;
        self.at(v,mon,Some(model),|| quantile(rng.next_u32(),0))
    }

    pub(super) fn at(&self, v: &PlayerView<'_>, mon: &MonView, model: Option<Model>, next: impl FnOnce() -> f64)
        -> Option<usize> {
        let classes = self.candidates(mon);
        if classes.is_empty() { return None; }
        let mut point = next();
        if !(0.0..1.).contains(&point) { return None; }
        let p = match model {
            Some(Model::Uniform) => vec![1./classes.len() as f64; classes.len()],
            Some(Model::Calibrated) => {
                let rows: Vec<_> = classes.iter().map(|c| features(v,mon,c)).collect();
                distribution(&FIT,&rows)
            }
            None => support::empirical(&classes),
        };
        for (class, prob) in classes.iter().zip(p) {
            if point < prob {
                let i = (point / prob * class.members.len() as f64) as usize;
                return class.members.get(i).copied();
            }
            point -= prob;
        }
        None
    }
}

pub(super) fn quantile(phase: u32, draw: usize) -> f64 {
    (f64::from(phase) / 4294967296. + draw as f64 / 5.).fract()
}

fn speed_conflict(v: &PlayerView<'_>, mon: &MonView, set: &PokemonSet, scarf: ItemId) -> bool {
    let ours = &v.my_side().last_turn[0];
    let theirs = &v.foe_side().last_turn[0];
    let dex = v.public.config.dex;
    let (Some(a), Some(b)) = (ours.move_id, theirs.move_id) else { return false };
    if ours.action != TurnAction::Move || theirs.action != TurnAction::Move ||
        ours.called_by.is_some() || theirs.called_by.is_some() || ours.order == theirs.order ||
        dex.move_(a).priority != dex.move_(b).priority { return false; }
    let Investment::Evs { evs, ivs } = set.investment else { return false };
    let speed = calc_stat(Stat::Spe, dex.species(mon.species).base_stats[Stat::Spe],
        ivs[Stat::Spe], evs[Stat::Spe], mon.level, set.nature);
    let own = &v.own.mons[0];
    let effective = |side: &super::PublicSide, raw, status, item| {
        let mut value = u32::from(apply_stage(raw, side.slots[0].boosts[4]));
        if item == Some(scarf) { value = value * 3 / 2; }
        if side.condition(C::Tailwind).layers != 0 { value *= 2; }
        if status == StatusKind::Paralysis { value /= 2; }
        value
    };
    let item = match mon.item {
        ItemState::Unknown => set.item,
        ItemState::Known(i) => Some(i),
        _ => None,
    };
    let x = effective(v.my_side(), own.stats[4], own.status, own.item);
    let y = effective(v.foe_side(), speed, mon.status, item);
    let room = v.public.field.pseudo_weather(pikapro::event::FieldEffect::TrickRoom).is_some();
    x != y && ((x > y) ^ room) != (ours.order < theirs.order)
}

fn features(v: &PlayerView<'_>, mon: &MonView, c: &Class) -> Features {
    let dex = v.public.config.dex;
    let item = |name| dex.item_by_name(name).expect("Gen 9 item");
    let held = |name| c.set.item == Some(item(name));
    let hidden = mon.item == ItemState::Unknown;
    let active = &v.foe_side().slots[0];
    let injured = mon.hp.is_known() && mon.hp.hp < mon.hp.max;
    let orb = held("Flame Orb") || held("Toxic Orb");
    let choice = held("Choice Scarf") || held("Choice Band") || held("Choice Specs");
    let last = &v.foe_side().last_turn[0];
    let hazards = [C::StealthRock, C::Spikes, C::StickyWeb, C::ToxicSpikes].iter()
        .any(|&h| v.foe_side().condition(h).layers > 0);
    let announces = ["Intimidate", "Drizzle", "Drought", "Sand Stream", "Snow Warning",
        "Pressure", "Frisk", "Download", "Trace"].iter()
        .any(|name| Some(c.set.ability) == dex.ability_by_name(name));
    [
        (c.members.len() as f64).ln(),
        f64::from(hidden && (held("Leftovers") || held("Black Sludge")) && injured),
        f64::from(hidden && orb && active.turns_active >= 2 && mon.status == StatusKind::None),
        f64::from(hidden && (held("Air Balloon") || held("Booster Energy"))),
        f64::from(hidden && held("Life Orb") && last.dealt[0] > 0),
        f64::from(hidden && choice && mon.moves.len() >= 2),
        f64::from(hidden && held("Heavy-Duty Boots") && hazards),
        f64::from(mon.base_ability.known().is_none() && announces),
        f64::from(speed_conflict(v, mon, &c.set, item("Choice Scarf"))),
        f64::from(hidden && held("Sitrus Berry") && mon.hp.is_known() && mon.hp.hp * 2 <= mon.hp.max),
    ]
}

pub(super) fn distribution<const N: usize>(weights: &[f64;N], rows: &[[f64;N]]) -> Vec<f64> {
    let mut values: Vec<_> = rows.iter().map(|x| x.iter().zip(weights).map(|(a,b)| a*b).sum::<f64>()).collect();
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    for x in &mut values { *x = (*x-max).exp(); }
    let sum = values.iter().sum::<f64>();
    for x in &mut values { *x /= sum; }
    values
}

struct Observation {
    seed: u64,
    rows: Vec<Features>,
    truth: Option<usize>,
}

fn observations(source: &Teams, pool: &Pool, dataset: &Dataset) -> Result<Vec<Observation>> {
    let mut out = Vec::new();
    for (me, tape) in reanalysis::games(dataset, 0..u64::MAX)? {
        reanalysis::checkpoint();
        let teams = continuations::matchup(source, tape.match_seed)?;
        let registration: Vec<_> = teams[me.foe().index()].sets.iter().cloned().map(key).collect();
        continuations::replay(teams, &tape, me, |_, v, shown, _, played| {
            if played.is_none() || shown.request() != Request::Move || shown.slot(0).len() < 2 {
                return Ok(());
            }
            let (row, mon) = v.foe_side().active(0).ok_or("missing foe")?;
            if mon.is_fainted() { return Ok(()); }
            let classes = pool.candidates(mon);
            let rows = classes.iter().map(|c| features(v, mon, c)).collect();
            let actual = registration.get(row as usize).ok_or("unknown preview row")?;
            let truth = classes.iter().position(|c| c.set == *actual);
            out.push(Observation { seed: tape.match_seed, rows, truth });
            Ok(())
        })?;
    }
    Ok(out)
}

fn fit(data: &[Observation]) -> Features {
    let mut w = [0.; D];
    for epoch in 0..24 {
        reanalysis::checkpoint();
        let rate = 0.025 / f64::from(1+epoch).sqrt();
        for obs in data {
            let Some(target) = obs.truth else { continue };
            if obs.rows.len() < 2 { continue; }
            let p = distribution(&w, &obs.rows);
            for (j, value) in w.iter_mut().enumerate() {
                let mean = obs.rows.iter().zip(&p).map(|(r,prob)| r[j]*prob).sum::<f64>();
                *value += rate * (obs.rows[target][j] - mean - 0.0005 * *value);
            }
        }
    }
    w
}

fn loss(obs: &Observation, w: &Features) -> [f64; 3] {
    let p = distribution(w, &obs.rows);
    let truth = obs.truth.map_or(0., |i| p[i]);
    let concentration = p.iter().map(|x| x*x).sum::<f64>();
    let exact = 1. + concentration - 2.*truth;
    [exact, exact + (1.-concentration)/5., 1.-(1.-truth).powi(5)]
}

fn compare(data: &[Observation], w: &Features) -> Result<String> {
    let mut empirical = [0.; D];
    empirical[0] = 1.;
    let mut means = Vec::new();
    for group in data.chunk_by(|a,b| a.seed == b.seed) {
        let mut scores = [[0.; 3]; 3];
        let mut count = 0;
        for obs in group.iter().filter(|x| !x.rows.is_empty()) {
            for (s,model) in scores.iter_mut().zip([&empirical, &[0.;D], w]) {
                for (value, cost) in s.iter_mut().zip(loss(obs, model)) { *value += cost; }
            }
            count += 1;
        }
        if count > 0 { means.push(scores.map(|s| s.map(|x| x/f64::from(count)))); }
    }
    if means.len() != 256 { return Err("expected 256 represented seeds".into()); }
    let n = means.len() as f64;
    let mut report = format!("observations={} empty={} represented={} seeds={}",
        data.len(), data.iter().filter(|x| x.rows.is_empty()).count(),
        data.iter().filter(|x| x.truth.is_some()).count(), means.len());
    for (k,name) in ["brier","five_brier","five_coverage"].into_iter().enumerate() {
        use std::fmt::Write;
        let avg = [0,1,2].map(|i| means.iter().map(|m| m[i][k]).sum::<f64>() / n);
        let se = |i:usize| (means.iter().map(|m| (m[2][k]-m[i][k]-(avg[2]-avg[i])).powi(2))
            .sum::<f64>() / (n*(n-1.))).sqrt();
        write!(report, "\n{name} empirical={:.8} uniform={:.8} fitted={:.8} se_empirical={:.8} se_uniform={:.8}",
            avg[0],avg[1],avg[2],se(0),se(1))?;
    }
    Ok(report)
}

pub fn run() -> Result<()> {
    reanalysis::watch_signals()?;
    let source = Teams::gen9ou_sets()?;
    let pool = Pool::new(&Projection::new(Policy::Visits22k)?.prior);
    let mut training = Vec::new();
    for dataset in &TRAIN { training.extend(observations(&source, &pool, dataset)?); }
    let weights = fit(&training);
    if !weights.iter().zip(FIT).all(|(a,b)| (a-b).abs() < 1e-10) { return Err("posterior fit drift".into()); }
    let mut report = format!("training={} weights={weights:?}", training.len());
    for dataset in [VALIDATE, REPLICATE] {
        let data = observations(&source, &pool, &dataset)?;
        report.push_str(&format!("\n{} {}", dataset.directory, compare(&data, &weights)?));
    }
    reanalysis::checkpoint();
    println!("{report}");
    Ok(())
}

#[test]
fn frequency_control_and_missing_truth_are_scored_exactly() {
    let mut freq = [0.; D];
    freq[0] = 1.;
    let mut a = [0.; D];
    a[0] = 3_f64.ln();
    let mut obs = Observation { seed: 1, rows: vec![a,[0.;D]], truth: Some(0) };
    assert!((loss(&obs, &freq)[0] - 0.125).abs() < 1e-12);
    assert_eq!(loss(&obs, &[0.; D]), [0.5,0.6,0.96875]);
    obs.truth = None;
    assert!((loss(&obs, &freq)[0] - 1.625).abs() < 1e-12);
    assert_eq!(loss(&obs, &freq)[2], 0.);
    assert_eq!(fit(&[obs]), [0.;D]);
}

#[test]
fn reweighting_uses_visible_damage_and_respects_revealed_items() {
    use pikapro::{Battle, BattleOptions, Seed, SideId};
    use pikapro_view::{OwnOverlay, PublicTracker};

    let teams = continuations::matchup(&Teams::gen9ou_sets().unwrap(), 100).unwrap();
    let mut a = teams[1].sets[0].clone();
    let dex = super::Format::gen9_ou().dex;
    a.item = dex.item_by_name("Leftovers");
    let mut b = a.clone();
    b.item = dex.item_by_name("Heavy-Duty Boots");
    let mut reordered = a.clone();
    reordered.moves.swap(0,1);
    let pool = Pool::new(&HashMap::from([(a.species, vec![a.clone(), reordered, b])]));
    let mut battle = Battle::new(super::Format::gen9_ou(), teams, BattleOptions::new(Seed::fast(1))).unwrap();
    let mut tracker = PublicTracker::for_format(battle.format());
    for side in SideId::BOTH { battle.submit(side, super::Choice::team(&[0,1,2,3,4,5])).unwrap(); }
    for event in battle.drain_events() { tracker.apply(&event); }
    let own = OwnOverlay::from_request(&battle.request_data(SideId::P1));
    let count = |tracker: &PublicTracker, model| {
        let view = PlayerView::new(SideId::P1, tracker, &own);
        let mut rng = BattleRng::new(Seed::fast(42));
        (0..1024).filter(|_| pool.draw(model, &view, &mut rng).unwrap() < 2).count()
    };
    let i = tracker.sides[1].slots[0].row.unwrap() as usize;
    let active = &mut tracker.sides[1].mons[i];
    active.item = ItemState::Unknown;
    active.hp.hp = active.hp.max/2;
    assert!((440..580).contains(&count(&tracker, Model::Uniform)));
    assert!(count(&tracker, Model::Calibrated) < 120);
    tracker.sides[1].mons[i].item = ItemState::Known(a.item.unwrap());
    assert_eq!(count(&tracker, Model::Calibrated), 1024);
}
