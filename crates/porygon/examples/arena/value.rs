//! Experimental antisymmetric position evaluation from public features.
use std::path::Path;

use pikapro::{Battle, BattleOptions, Format, Request, Seed, SideId, state::SideCondition};
use pikapro_view::{PublicTracker, StatusKind};
use porygon::{Manifest, Outcome, Teams, archive, contract::{Fnv1a, Stream, splitmix64, stream_seed},
    shard::hex, teams::OPPONENT_MASK};

const WIDTH: usize = 16;
const INPUTS: usize = 96;
type Hidden = [f32; WIDTH];

#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    input: [Hidden; INPUTS],
    output: Hidden,
}

fn features(public: &PublicTracker) -> Vec<(usize, f32)> {
    let mut active = Vec::with_capacity(64);
    for side in SideId::BOTH {
        let sign = if side == SideId::P1 { 1.0 } else { -1.0 };
        let team = public.side(side);
        for mon in &team.mons {
            if mon.is_fainted() { continue; }
            let hp = if mon.hp.max == 0 { 1.0 } else { mon.hp.hp as f32 / mon.hp.max as f32 };
            let offset = if mon.is_active() { 0 } else { 10 };
            active.push((offset, sign * hp));
            active.push((offset + 1, sign));
            if mon.status != StatusKind::None { active.push((offset + 2 + mon.status as usize, sign)); }
            let types = public.config.dex.species(mon.species).types;
            for ty in [Some(types.primary), types.secondary].into_iter().flatten() {
                active.push((40 + offset * 3 + ty as usize, sign * hp));
            }
        }
        for (i, stage) in team.slots[0].boosts.iter().enumerate() {
            if *stage != 0 { active.push((20 + i, sign * *stage as f32)); }
        }
        if !team.tera_used { active.push((27, sign)); }
        for (i, condition) in [SideCondition::Spikes, SideCondition::StealthRock, SideCondition::ToxicSpikes,
            SideCondition::StickyWeb, SideCondition::Reflect, SideCondition::LightScreen, SideCondition::Tailwind]
            .into_iter().enumerate() {
            let layers = team.condition(condition).layers;
            if layers > 0 { active.push((28 + i, sign * layers as f32)); }
        }
    }
    active
}

impl Net {
    fn new() -> Self {
        let initial = |i| (splitmix64(i) as f64 / u64::MAX as f64 - 0.5) as f32 * 0.08;
        Self {
            input: std::array::from_fn(|i| std::array::from_fn(|j| initial((i * WIDTH + j) as u64))),
            output: std::array::from_fn(|j| initial((INPUTS * WIDTH + j) as u64)),
        }
    }

    fn predict(&self, features: &[(usize, f32)]) -> (f32, Hidden) {
        let mut hidden = [0.0f32; WIDTH];
        for &(i, x) in features {
            for (h, w) in hidden.iter_mut().zip(self.input[i]) { *h += x * w; }
        }
        let hidden = hidden.map(|x| x.clamp(-1.0, 1.0));
        let logit: f32 = hidden.iter().zip(self.output).map(|(h, w)| h * w).sum();
        (1.0 / (1.0 + (-logit).exp()), hidden)
    }

    pub fn score(&self, public: &PublicTracker, side: SideId) -> f64 {
        let p1 = self.predict(&features(public)).0 as f64;
        if side == SideId::P1 { 2.0 * p1 - 1.0 } else { 1.0 - 2.0 * p1 }
    }

    fn update(&mut self, features: &[(usize, f32)], target: f32) {
        let (predicted, hidden) = self.predict(features);
        let step = 0.002 * (target - predicted);
        for (j, h) in hidden.into_iter().enumerate() {
            if h.abs() < 1.0 {
                let delta = step * self.output[j];
                for &(i, x) in features { self.input[i][j] += x * delta; }
            }
            self.output[j] += step * h;
        }
    }

    fn schema() -> [u8; 32] {
        let mut hash = Fnv1a::new();
        hash.write(&Manifest::gen9ou("experimental", "position-1").hash());
        hash.write(include_bytes!("value.rs"));
        hash.digest()
    }

    fn encode(&self, corpus: [u8; 32]) -> Vec<u8> {
        let mut bytes = Self::schema().to_vec();
        bytes.extend(corpus);
        for row in self.input.iter().chain([&self.output]) {
            for weight in row { bytes.extend(weight.to_le_bytes()); }
        }
        let mut digest = Fnv1a::new();
        digest.write(&bytes);
        bytes.extend(digest.digest());
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<(Self, String), String> {
        if bytes.len() != 96 + (INPUTS + 1) * WIDTH * 4 || bytes[..32] != Self::schema() {
            return Err("incompatible position model".into());
        }
        let (body, trailer) = bytes.split_at(bytes.len() - 32);
        let mut hash = Fnv1a::new();
        hash.write(body);
        if hash.digest() != trailer { return Err("position model checksum mismatch".into()); }
        let mut net = Self::new();
        let weights = net.input.iter_mut().chain([&mut net.output]).flatten();
        for (w, raw) in weights.zip(body[64..].chunks_exact(4)) {
            *w = f32::from_le_bytes(raw.try_into().unwrap());
            if !w.is_finite() { return Err("nonfinite position weight".into()); }
        }
        Ok((net, hex(trailer)))
    }
}

pub fn fit(inputs: &[String], path: &Path) -> Result<(), String> {
    let source = Teams::gen9ou_sets()?;
    let mut corpus = Fnv1a::new();
    let mut model = Net::new();
    let mut positions = 0u64;
    let mut seen = std::collections::BTreeSet::new();
    for input in inputs {
        let count = archive::visit(Path::new(input), |shard, _| {
            if !shard.matches_source("sets") || !seen.insert(shard.match_id) {
                return Err("incompatible or repeated training record".into());
            }
            let seed = shard.match_seed;
            let mut teams = [source.generate(stream_seed(seed, Stream::Teams))?,
                source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?];
            if shard.swapped { teams.swap(0, 1); }
            let mut battle = Battle::new(Format::gen9_ou(), teams,
                BattleOptions::new(Seed::fast(stream_seed(seed, Stream::Battle)))).map_err(|e| e.to_string())?;
            let target = match shard.outcome {
                Outcome::P1 => 1.0,
                Outcome::P2 => 0.0,
                Outcome::Draw => 0.5,
                Outcome::Aborted => return Err("aborted training match".into()),
            };
            let mut tracker = PublicTracker::for_format(battle.format());
            let mut tape = shard.decisions.iter();
            for request in 1..=porygon::engine::MAX_REQUESTS {
                if battle.is_over() { break; }
                for event in battle.drain_events() { tracker.apply(&event); }
                let pending = SideId::BOTH.map(|side| battle.request(side));
                if !matches!(pending[0], Request::TeamPreview { .. }) {
                    model.update(&features(&tracker), target);
                    positions += 1;
                }
                for side in SideId::BOTH.into_iter().filter(|s| pending[s.index()] != Request::Wait) {
                    let d = tape.next().ok_or("short position tape")?;
                    if (request, side) != (d.request, d.side) { return Err("wrong position request".into()); }
                    let c = pikapro_protocol::parse_choice_for(&battle, side, &d.choice, &[])
                        .map_err(|e| format!("position choice: {e:?}"))?;
                    if pikapro_protocol::format_choice(&c, 1) != d.choice { return Err("noncanonical choice".into()); }
                    battle.submit(side, c).map_err(|e| format!("position submit: {e:?}"))?;
                }
            }
            let result = battle.result().ok_or("missing result")?;
            let winner = match result.winner {
                Some(SideId::P1) => Outcome::P1, Some(SideId::P2) => Outcome::P2, None => Outcome::Draw,
            };
            if tape.next().is_some() || result.turns != shard.turns || winner != shard.outcome {
                return Err(format!("position replay drift at {seed}"));
            }
            corpus.write(&shard.encode());
            Ok(())
        })?;
        if count == 0 { return Err(format!("empty corpus {input}")); }
    }
    if positions == 0 { return Err("no training examples".into()); }
    let bytes = model.encode(corpus.digest());
    let (_, id) = Net::decode(&bytes)?;
    use std::io::Write;
    let mut file = std::fs::File::create_new(path).map_err(|e| e.to_string())?;
    file.write_all(&bytes).and_then(|_| file.sync_all()).map_err(|e| e.to_string())?;
    println!("{} matches, {positions} public positions, model {id}", seen.len());
    Ok(())
}

#[test]
fn signed_features_learn_and_corrupt_weights_fail_closed() {
    let mut model = Net::new();
    let x = [(0, 0.7), (21, -1.0)];
    let before = model.predict(&x).0;
    for _ in 0..100 { model.update(&x, 1.0); }
    let after = model.predict(&x).0;
    assert!(after > before);
    assert!((after + model.predict(&[(0, -0.7), (21, 1.0)]).0 - 1.0).abs() < 1e-6);
    let mut bytes = model.encode([0; 32]);
    assert_eq!(Net::decode(&bytes).unwrap().0, model);
    bytes[66] ^= 1;
    assert!(Net::decode(&bytes).is_err());
}
