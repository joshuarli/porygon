//! Experimental online logistic regression on chosen actions and final scores.
//! Execution evidence is collected separately and never enters a decision feature.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::Path;

use pikapro::{Battle, BattleEvent, BattleOptions, Choice, Format, Request, Seed, SideId, SlotAction,
    data::MoveId, event::DamageSource};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};

use crate::agents::{Features, WIDTH};
use crate::contract::{Fnv1a, Manifest, Outcome, Stream, stream_seed};
use crate::shard::{Shard, hex};
use crate::teams::Teams;

#[derive(Debug, Default)]
pub struct Model {
    pub(crate) identity: String,
    weights: [f64; WIDTH],
    residuals: BTreeMap<MoveId, f64>,
}

fn schema() -> String {
    hex(&Manifest::gen9ou("experimental", "action-value-v2").hash())
}

impl Model {
    pub(crate) fn value(&self, features: &Features) -> f64 {
        let logit: f64 = self.weights.iter().zip(features.0).map(|(w, x)| w * x).sum();
        1.0 / (1.0 + (-logit).exp())
    }

    pub(crate) fn adjustment(&self, features: &Features, id: MoveId) -> f64 {
        let mut position = *features;
        position.0[5..].fill(0.0);
        let advantage = self.value(features) - self.value(&position);
        let correction = self.residuals.get(&id).copied().unwrap_or(0.0)
            .clamp(-features.0[5], (features.0[2] - features.0[5]).max(0.0));
        50.0 * advantage + 100.0 * correction
    }

    fn update(&mut self, features: Features, outcome: f64) {
        let step = 0.005 * (outcome - self.value(&features));
        for (weight, value) in self.weights.iter_mut().zip(features.0) {
            *weight += step * value;
        }
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut fields = std::str::from_utf8(bytes).map_err(|e| e.to_string())?.split_whitespace();
        if fields.next() != Some("porygon-value-2") || fields.next() != Some(schema().as_str()) {
            return Err("incompatible value model or engine".into());
        }
        crate::shard::parse_hex32(fields.next().ok_or("missing training fingerprint")?)?;
        let mut model = Self::default();
        for weight in &mut model.weights {
            *weight = fields.next().ok_or("missing weight")?.parse().map_err(|_| "invalid weight")?;
            if !weight.is_finite() {
                return Err("non-finite weight".into());
            }
        }
        for pair in fields {
            let (id, value) = pair.split_once('=').ok_or("missing residual")?;
            let id = MoveId(id.parse().map_err(|_| "invalid move id")?);
            let value: f64 = value.parse().map_err(|_| "invalid residual")?;
            if !(-1.0..=1.0).contains(&value) || model.residuals.insert(id, value).is_some() {
                return Err("duplicate or invalid residual".into());
            }
        }
        let mut hash = Fnv1a::new();
        hash.write(bytes);
        model.identity = format!("knowledge-v3-{}", hex(&hash.digest()));
        Ok(model)
    }
}

#[derive(Default, Debug)]
pub struct Evidence {
    pub examples: u64,
    pub selected: u64,
    pub executed: u64,
    pub matched: u64,
    pub direct_hits: u64,
    pub indirect_hits: u64,
    pub unattributed_hits: u64,
    pub direct_faints: u64,
    pub other_faints: u64,
}

#[derive(Default)]
struct Attribution {
    pending: [Option<(u8, MoveId)>; 2],
    selected: [Option<usize>; 2],
    executing: Option<usize>,
    target: Option<(SideId, u8)>,
    lethal: [Option<u8>; 2],
}

impl Attribution {
    fn observe(&mut self, event: &BattleEvent, totals: &mut Evidence) {
        match *event {
            BattleEvent::Move { user, move_id, target, from } => {
                totals.executed += 1;
                self.executing = None;
                if from.is_none() && self.pending[user.pos.side.index()].take() == Some((user.id, move_id)) {
                    totals.matched += 1;
                    self.executing = self.selected[user.pos.side.index()].take();
                }
                self.target = target.filter(|t| t.pos.side != user.pos.side).map(|t| (t.pos.side, t.id));
            }
            BattleEvent::Damage { target, source, hp, .. } => {
                let direct = source == DamageSource::Move && self.target == Some((target.pos.side, target.id));
                if direct {
                    totals.direct_hits += 1;
                } else if source == DamageSource::Move {
                    totals.unattributed_hits += 1;
                } else {
                    totals.indirect_hits += 1;
                }
                self.lethal[target.pos.side.index()] = (direct && hp == 0).then_some(target.id);
            }
            BattleEvent::Faint { actor } => {
                if self.lethal[actor.pos.side.index()].take() == Some(actor.id) {
                    totals.direct_faints += 1;
                } else {
                    totals.other_faints += 1;
                }
                self.pending[actor.pos.side.index()] = None;
            }
            BattleEvent::Switch { actor, .. } | BattleEvent::Drag { actor, .. } => {
                self.pending[actor.pos.side.index()] = None;
                self.lethal[actor.pos.side.index()] = None;
                self.target = None;
            }
            BattleEvent::Turn { .. } => *self = Self::default(),
            BattleEvent::Upkeep | BattleEvent::Blank | BattleEvent::Cant { .. } => self.target = None,
            _ => {}
        }
    }
}

pub fn train(dir: &Path, team_mode: &str, examples: &mut impl std::io::Write) -> Result<(String, Evidence), String> {
    let source = match team_mode {
        "uniform" => Teams::gen9ou_uniform()?,
        "sets" => Teams::gen9ou_sets()?,
        _ => return Err("expected uniform or sets".into()),
    };
    let mut model = Model::default();
    let mut evidence = Evidence::default();
    let mut calibration = BTreeMap::<MoveId, (f64, u64)>::new();
    let mut corpus = Fnv1a::new();
    let mut manifest = None;
    examples.write_all(format!("porygon-examples-2 {}\n", schema()).as_bytes()).map_err(|e| e.to_string())?;
    crate::archive::visit(dir, |record, _| {
        if !record.matches_source(team_mode) {
            return Err(format!("unknown or incompatible training provenance at {}", record.match_id));
        }
        if manifest.replace(record.manifest_hash).is_some_and(|old| old != record.manifest_hash) {
            return Err("mixed training manifests".into());
        }
        corpus.write(&record.encode());
        for example in replay(&source, record, &mut evidence)? {
            let score = match record.outcome {
                Outcome::Draw => 0.5,
                Outcome::P1 => f64::from(example.side == SideId::P1),
                Outcome::P2 => f64::from(example.side == SideId::P2),
                Outcome::Aborted => return Err("aborted training record".into()),
            };
            model.update(example.features, score);
            if let Some(actual) = example.direct {
                let (error, count) = calibration.entry(example.id).or_default();
                *error += actual - example.features.0[5];
                *count += 1;
            }
            evidence.examples += 1;
            examples.write_all(&record.match_id.0)
                .and_then(|_| examples.write_all(&example.request.to_le_bytes()))
                .and_then(|_| examples.write_all(&[example.side.index() as u8, example.slot, (2.0 * score) as u8]))
                .and_then(|_| examples.write_all(&example.features.0.map(|v| (v * 255.0).round() as u8)))
                .and_then(|_| examples.write_all(&example.counterfactuals))
                .and_then(|_| examples.write_all(&example.id.0.to_le_bytes()))
                .and_then(|_| examples.write_all(&[example.direct.map_or(255, |v| (v * 254.0).round() as u8)]))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
    if evidence.examples == 0 {
        return Err("no training examples".into());
    }
    let weights = model.weights.map(|w| w.to_string()).join(" ");
    let residuals = calibration.into_iter().map(|(id, (error, count))| {
        format!("{}={}", id.0, error / (count as f64 + 32.0))
    }).collect::<Vec<_>>().join(" ");
    Ok((format!("porygon-value-2 {} {} {weights} {residuals}\n", schema(), hex(&corpus.digest())), evidence))
}

struct Example {
    request: u32,
    side: SideId,
    slot: u8,
    id: MoveId,
    target_row: u8,
    direct: Option<f64>,
    features: Features,
    counterfactuals: [u8; 4],
}

fn replay(source: &Teams, record: &Shard, totals: &mut Evidence) -> Result<Vec<Example>, String> {
    let seed = record.match_seed;
    let mut teams = [source.generate(stream_seed(seed, Stream::Teams))?,
        source.generate(stream_seed(seed ^ crate::teams::OPPONENT_MASK, Stream::Teams))?];
    if record.swapped {
        teams.swap(0, 1);
    }
    let format = Format::gen9_ou();
    let options = BattleOptions::new(Seed::fast(stream_seed(seed, Stream::Battle)));
    let mut battle = Battle::new(format.clone(), teams, options).map_err(|e| e.to_string())?;
    let mut tracker = PublicTracker::for_format(&format);
    let mut events = Attribution::default();
    let mut examples: Vec<Example> = Vec::new();
    let mut decisions = record.decisions.iter();
    for request in 1..=crate::engine::MAX_REQUESTS + 1 {
        for event in battle.drain_events() {
            events.observe(&event, totals);
            let mut credit = None;
            if let Some(i) = events.executing {
                let example = &mut examples[i];
                match event {
                    BattleEvent::Move { target: Some(target), .. }
                        if tracker.row_of_actor(&target) == Some(example.target_row)
                            && target.pos.side == example.side.foe() => example.direct = Some(0.0),
                    BattleEvent::Damage { target, source: DamageSource::Move, .. }
                        if events.target == Some((target.pos.side, target.id))
                            && tracker.row_of_actor(&target) == Some(example.target_row) => {
                        if let Some(mon) = tracker.side(target.pos.side).mon(example.target_row) {
                            credit = Some((i, target.pos.side, mon.hp));
                        }
                    }
                    _ => {}
                }
            }
            tracker.apply(&event);
            if let Some((i, side, before)) = credit {
                let example = &mut examples[i];
                if let Some(actual) = &mut example.direct
                    && let Some(mon) = tracker.side(side).mon(example.target_row)
                    && before.max > 0 && before.max == mon.hp.max {
                    *actual += f64::from(before.hp.saturating_sub(mon.hp.hp)) / f64::from(before.max);
                    *actual = actual.min(1.0);
                }
            }
        }
        if let Some(result) = battle.result() {
            let outcome = match result.winner {
                Some(SideId::P1) => Outcome::P1,
                Some(SideId::P2) => Outcome::P2,
                None => Outcome::Draw,
            };
            if decisions.next().is_some() || result.turns != record.turns || outcome != record.outcome {
                return Err(format!("terminal replay drift at seed {seed}"));
            }
            return Ok(examples);
        }
        let pending = SideId::BOTH.map(|side| battle.request(side) != Request::Wait);
        for side in SideId::BOTH.into_iter().filter(|s| pending[s.index()]) {
            let decision = decisions.next().ok_or("incomplete decision tape")?;
            if (decision.side, decision.request) != (side, request) {
                return Err("decision belongs to another side or request".into());
            }
            let choice = pikapro_protocol::parse_choice_for(&battle, side, &decision.choice, &[])
                .map_err(|e| format!("decode: {e:?}"))?;
            if let Choice::Actions(actions) = choice
                && let SlotAction::Move { index, gimmick, .. } = actions[0] {
                let own = OwnOverlay::from_request(&battle.request_data(side));
                let view = PlayerView::new(side, &tracker, &own);
                totals.selected += 1;
                events.selected[side.index()] = None;
                if let Some(mon) = own.mons.first()
                    && let Some(id) = crate::agents::selected_move(&view, index) {
                    events.pending[side.index()] = Some((mon.id, id));
                    if gimmick.is_none() && let Some(features) = Features::new(&view, id) {
                        let legal = pikapro::legal::shown_actions(&battle, side, &own.revealed());
                        let mut rng = pikapro::BattleRng::new(Seed::fast(
                            stream_seed(seed, Stream::AgentP1) ^ (u64::from(request) << 1) ^ side.index() as u64
                        ));
                        let mut counterfactuals = [255; 4];
                        if let Some(values) = crate::Search::default().values(&view, &legal, &mut rng) {
                            for (candidate, value) in values {
                                if let Choice::Actions(slots) = candidate
                                    && let SlotAction::Move { index, .. } = slots[0] {
                                    counterfactuals[index as usize] = ((1.0 + value) * 127.0).round() as u8;
                                }
                            }
                        }
                        let target_row = view.foe_side().active(0).ok_or("missing action target")?.0;
                        events.selected[side.index()] = Some(examples.len());
                        examples.push(Example { request, side, slot: index, features, counterfactuals,
                            id, target_row, direct: None });
                    }
                }
            }
            battle.submit(side, choice).map_err(|e| format!("submit: {e:?}"))?;
        }
    }
    Err("replay exceeded request limit".into())
}
