//! A particle is always created from the player's own registration and
//! independent synthetic sets. Only its descendants may be forked.
#[cfg(test)]
#[path = "belief_tests.rs"]
mod tests;

use std::collections::HashMap;

use pikapro::{Battle, BattleOptions, BattleRng, Choice, Format, LegalActions, PokemonSet, Request,
    Seed, SideId, Team, data::SpeciesId};
use pikapro_protocol::{Perspective, Renderer, parse_choice_for, side_id};
use pikapro_validate::{SetInfo, check_preset};
use pikapro_view::{OwnOverlay, OwnRequest, PlayerView, PublicTracker};
use porygon::{Teams, agent::Agent, agents::Heuristic};

use super::tree::{Method, select};

pub struct Prior(HashMap<SpeciesId, Vec<PokemonSet>>);

impl Prior {
    pub fn generate(source: &Teams) -> Result<Self, String> {
        let mut sets = HashMap::<_, Vec<_>>::new();
        for seed in 72000..76096 {
            for set in source.generate(seed)?.sets {
                sets.entry(set.species).or_default().push(set);
            }
        }
        Ok(Self(sets))
    }

    pub fn group(&mut self) {
        for sets in self.0.values_mut() { super::strata::group(sets); }
    }

    fn draw(&self, view: &PlayerView<'_>, rng: &mut BattleRng, anchor: Option<&Team>,
            mut strata: Option<(&mut [usize; 6], usize)>) -> Option<Team> {
        let mut sets = Vec::new();
        for mon in &view.foe_side().mons {
            let candidates = self.0.get(&mon.details_species)?.iter().filter(|s| {
                s.level == mon.level && mon.moves.iter().all(|m| s.moves.contains(&m.id))
                    && mon.own_item.of(mon.item).is_none_or(|item| Some(item) == s.item)
                    && mon.base_ability.known().is_none_or(|a| a == s.ability)
                    && mon.tera_type.is_none_or(|ty| Some(ty) == s.tera_type)
            }).collect::<Vec<_>>();
            if candidates.is_empty() { return None; }
            let retained = anchor.and_then(|team| team.sets.iter().find(|s|
                s.species == mon.details_species && s.gender == Some(mon.gender)
                    && candidates.iter().any(|candidate|
                        candidate.ability == s.ability && candidate.item == s.item
                        && candidate.tera_type == s.tera_type && candidate.moves == s.moves)));
            let mut set = if let Some((offsets, k)) = strata.as_mut() {
                let offset = offsets.get_mut(sets.len())?;
                if *k == 0 { *offset = rng.random((3 * candidates.len()) as u32) as usize; }
                candidates[super::strata::index(candidates.len(), *offset, *k)].clone()
            } else {
                retained.unwrap_or_else(|| *rng.sample(&candidates)).clone()
            };
            set.gender = Some(mon.gender);
            sets.push(set);
        }
        if sets.len() != 6 { return None; }
        let team = Team::new(sets);
        let info = team.sets.iter().map(|s| SetInfo::new(s, "", false)).collect::<Vec<_>>();
        let checked = check_preset(&Format::gen9_ou(), &team, &info);
        checked.messages.is_empty().then_some(checked.team)
    }
}

struct Frame {
    lines: Vec<String>,
    overlay: OwnOverlay,
    played: Option<Choice>,
    accepted_seed: Option<std::cell::Cell<Option<Seed>>>,
}

pub(crate) struct Particle {
    pub battle: Battle,
    pub public: PublicTracker,
}

fn seed(rng: &mut BattleRng) -> Seed {
    Seed::fast((u64::from(rng.next_u32()) << 32) | u64::from(rng.next_u32()))
}

#[derive(Debug)]
pub struct Loss {
    request: usize,
    matched: usize,
    predicted: String,
    observed: String,
}

impl Loss {
    pub fn report(&self, seed: u64, side: SideId) {
        eprintln!("loss\t{seed}\t{side:?}\t{}\t{}\t{:?}\t{:?}",
            self.request, self.matched, self.predicted, self.observed);
    }

    fn compare(&mut self, child: &Particle, frame: &Frame) {
        let side = frame.overlay.side;
        let log = Renderer::new(child.battle.format(), Perspective::Player(side)).log(child.battle.events());
        let matched = log.iter().zip(&frame.lines).take_while(|(a,b)| a == b).count();
        if matched < self.matched || (matched == self.matched && !self.predicted.is_empty()) { return; }
        self.matched = matched;
        if log != frame.lines {
            self.predicted = log.get(matched).cloned().unwrap_or_else(|| "end-of-log".into());
            self.observed = frame.lines.get(matched).cloned().unwrap_or_else(|| "end-of-log".into());
        } else {
            self.predicted = if child.battle.is_over() { "terminal" } else { "request mismatch" }.into();
            self.observed = format!("{:?}", frame.overlay.request);
        }
    }
}

impl Particle {
    fn start(own: &Team, foe: Team, initial: &Frame, rng: &mut BattleRng) -> Option<Self> {
        let mut teams = [own.clone(), foe];
        if initial.overlay.side == SideId::P2 { teams.swap(0, 1); }
        let battle = Battle::new(Format::gen9_ou(), teams, BattleOptions::new(seed(rng))).ok()?;
        let public = PublicTracker::for_format(battle.format());
        let mut particle = Self { battle, public };
        particle.accept(initial).then_some(particle)
    }

    fn accept(&mut self, frame: &Frame) -> bool {
        let side = frame.overlay.side;
        if self.battle.is_over() || OwnOverlay::from_request(&self.battle.request_data(side)) != frame.overlay {
            return false;
        }
        let renderer = Renderer::new(self.battle.format(), Perspective::Player(side));
        if renderer.log(self.battle.events()) != frame.lines { return false; }
        self.observe();
        true
    }

    pub fn observe(&mut self) {
        for e in self.battle.drain_events() { self.public.apply(&e); }
    }

    pub fn fork(&self, rng: &mut BattleRng) -> Self {
        Self { battle: self.battle.fork(seed(rng)), public: self.public }
    }

    pub fn advance(&mut self, me: SideId, ours: Option<Choice>, theirs: Option<Choice>) -> bool {
        let mut joint = [ours, theirs];
        if me == SideId::P2 { joint.swap(0, 1); }
        for side in SideId::BOTH {
            if (self.battle.request(side) == Request::Wait) != joint[side.index()].is_none() {
                return false;
            }
        }
        for side in SideId::BOTH {
            if let Some(c) = joint[side.index()] && self.battle.submit(side, c).is_err() { return false; }
        }
        true
    }

    fn condition(&self, last: &Frame, next: &Frame, rng: &mut BattleRng, attempts: usize,
                 counts: &mut Counts, mut loss: Option<&mut Loss>) -> Option<Self> {
        let me = next.overlay.side;
        let foe = me.foe();
        let reply = self.battle.request(foe);
        let prefix = format!("{}a:", side_id(foe));
        let tera = next.lines.iter().any(|l| l.starts_with(&format!("|-terastallize|{prefix}")));
        let mut proposal = None;
        for line in &next.lines {
            let mut fields = line.split('|').skip(1);
            let Some(kind) = fields.next() else { continue };
            if !fields.next().is_some_and(|name| name.starts_with(&prefix)) { continue; }
            if kind == "move" && reply == Request::Move {
                let suffix = if tera { " terastallize" } else { "" };
                let text = format!("move {}{suffix}", fields.next()?);
                proposal = parse_choice_for(&self.battle, foe, &text, &[]).ok();
                break;
            }
            if kind == "switch" {
                let species = self.battle.format().dex.species_by_name(fields.next()?.split(',').next()?)?;
                let own = OwnOverlay::from_request(&self.battle.request_data(foe));
                let index = own.mons.iter().position(|m| m.species == species)? as u8;
                proposal = Some(if matches!(reply, Request::TeamPreview { .. }) {
                    let mut order = [0, 1, 2, 3, 4, 5];
                    order.swap(0, index as usize);
                    Choice::team(&order)
                } else {
                    Choice::single(pikapro::SlotAction::Switch(index))
                });
                break;
            }
        }
        if reply != Request::Wait && proposal.is_none() { counts.unknown_reply += 1; }
        for attempt in 0..attempts {
            counts.proposals += 1;
            let answer = (reply != Request::Wait).then(|| proposal.unwrap_or_else(||
                self.battle.legal_actions(foe).sample(rng)));
            let cached = next.accepted_seed.as_ref().and_then(|s| s.get()).filter(|_| attempt == 0);
            let branch = cached.unwrap_or_else(|| seed(rng));
            if cached.is_some() { counts.reused += 1; }
            let mut child = Self { battle: self.battle.fork(branch), public: self.public };
            if !child.advance(me, last.played, answer) {
                counts.invalid_joint += 1;
                continue;
            }
            if child.accept(next) {
                if let Some(cache) = &next.accepted_seed { cache.set(Some(branch)); }
                if cached.is_some() { counts.reuse_hits += 1; }
                return Some(child);
            }
            if let Some(trace) = loss.as_deref_mut() { trace.compare(&child, next); }
            counts.observation_mismatch += 1;
        }
        None
    }
}

#[derive(Default, Debug)]
pub struct Counts {
    pub searched: usize,
    pub fallback: usize,
    pub simulations: usize,
    pub retained: usize,
    pub forced: usize,
    pub strategic: usize,
    pub prior_draw_failure: usize,
    pub initial_failure: usize,
    pub replay_failure: usize,
    pub hidden_restriction_present: usize,
    pub search_failure: usize,
    pub particles_survived: usize,
    pub particles_lost: usize,
    pub rescued: usize,
    pub refresh_attempts: usize,
    pub refreshed: usize,
    pub reused: usize,
    pub reuse_hits: usize,
    pub proposals: usize,
    pub invalid_joint: usize,
    pub unknown_reply: usize,
    pub observation_mismatch: usize,
    pub no_particle: usize,
}

pub struct Strategy<'a> {
    own: Team,
    prior: &'a Prior,
    method: Method<'a>,
    frames: Vec<Frame>,
    particles: Vec<Particle>,
    pub counts: Counts,
    pub first_loss: Option<Loss>,
    anchor: Option<Team>,
}

impl<'a> Strategy<'a> {
    pub fn new(own: Team, prior: &'a Prior, method: Method<'a>) -> Self {
        Self { own, prior, method, frames: Vec::new(), particles: Vec::new(),
            counts: Counts::default(),
            first_loss: None, anchor: None }
    }

    pub fn retry(&mut self, view: &PlayerView<'_>, shown: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let last = self.frames.last_mut()?;
        let rejected = last.played?;
        if shown.is_legal(&rejected) { return None; }
        self.particles.retain(|p| !p.battle.legal_actions(view.me).is_legal(&rejected));
        last.played = self.method.fallback().decide(view, shown, rng);
        last.played
    }

    pub fn condition(&mut self, view: &PlayerView<'_>, lines: Vec<String>, shown: &LegalActions,
                     rng: &mut BattleRng) -> Option<Choice> {
        let frame = Frame { lines, overlay: *view.own, played: None,
            accepted_seed: matches!(self.method, Method::Reuse | Method::Seeds | Method::Strata | Method::Opponent(_) | Method::Hybrid(_)).then(Default::default) };
        if let Some(last) = self.frames.last() {
            let before = self.particles.len();
            let mut trace = (before > 0 && self.first_loss.is_none()).then(|| Loss {
                request: self.frames.len() + 1, matched: 0, predicted: String::new(), observed: String::new(),
            });
            let mut survivors: Vec<_> = self.particles.iter().filter_map(|p|
                p.condition(last, &frame, rng, 48, &mut self.counts, trace.as_mut())).collect();
            if self.method == Method::Rescue && survivors.is_empty() {
                for particle in &self.particles {
                    if let Some(child) = particle.condition(last, &frame, rng, 336, &mut self.counts, trace.as_mut()) {
                        survivors.push(child);
                        self.counts.rescued += 1;
                        break;
                    }
                }
            }
            if survivors.is_empty() && let Some(mut loss) = trace {
                if loss.predicted.is_empty() { loss.predicted = "no compatible action".into(); }
                self.first_loss = Some(loss);
            }
            self.particles = survivors;
            self.counts.particles_survived += self.particles.len();
            self.counts.particles_lost += before - self.particles.len();
        }
        self.frames.push(frame);
        if view.own.request == OwnRequest::Wait { return None; }
        let baseline = Heuristic.decide(view, shown, rng)?;
        if !matches!(view.own.request, OwnRequest::TeamPreview { .. }) {
            let actions = shown.joint();
            if actions.len() < 2 { self.counts.forced += 1; }
            else { self.counts.strategic += 1; }
            let mut offsets = [0; 6];
            for attempt in 0..4 {
                if self.particles.len() >= 3 { break; }
                let anchor = self.anchor.as_ref().filter(|_| attempt == 0 && self.particles.is_empty());
                if anchor.is_some() { self.counts.refresh_attempts += 1; }
                let strata = (self.method == Method::Strata && attempt < 3).then_some((&mut offsets, attempt));
                let Some(team) = self.prior.draw(view, rng, anchor, strata) else {
                    self.counts.prior_draw_failure += 1;
                    continue;
                };
                let candidate = matches!(self.method, Method::Refresh | Method::Reuse | Method::Opponent(_) | Method::Hybrid(_)).then(|| team.clone());
                let Some(initial) = Particle::start(&self.own, team, &self.frames[0], rng) else {
                    self.counts.initial_failure += 1;
                    continue;
                };
                if let Some(p) = self.frames.windows(2).try_fold(initial, |p, f|
                    p.condition(&f[0], &f[1], rng, 48, &mut self.counts, None)) {
                    if anchor.is_some() { self.counts.refreshed += 1; }
                    self.anchor = candidate;
                    self.particles.push(p);
                } else {
                    self.counts.replay_failure += 1;
                }
            }
            self.counts.retained += self.particles.len();
            if actions.len() >= 2 && self.particles.is_empty() { self.counts.no_particle += 1; }
        }
        Some(baseline)
    }

    pub fn record(&mut self, choice: Choice) -> Option<&[Particle]> {
        self.frames.last_mut()?.played = Some(choice);
        Some(&self.particles)
    }

    pub fn step(&mut self, view: &PlayerView<'_>, lines: Vec<String>, shown: &LegalActions,
                rng: &mut BattleRng) -> Option<Choice> {
        let baseline = self.condition(view, lines, shown, rng)?;
        let mut choice = baseline;
        if !matches!(view.own.request, OwnRequest::TeamPreview { .. }) {
            let actions = shown.joint();
            if let Some(c) = select(&self.particles, view, shown, baseline, self.method, rng,
                                    &mut self.counts.simulations) {
                self.counts.searched += 1;
                choice = c;
            } else {
                self.counts.fallback += 1;
                if matches!(self.method, Method::Hybrid(_) | Method::Epoch(super::tree::Role::Fallback | super::tree::Role::Combined)) {
                    choice = self.method.fallback().decide(view, shown, &mut rng.clone())?;
                }
                if actions.len() >= 2 && !self.particles.is_empty() {
                    if self.particles.iter().any(|p| actions.iter().any(|c| !p.battle.legal_actions(view.me).is_legal(c))) {
                        self.counts.hidden_restriction_present += 1;
                    } else {
                        self.counts.search_failure += 1;
                    }
                }
            }
        }
        self.record(choice)?;
        Some(choice)
    }
}
