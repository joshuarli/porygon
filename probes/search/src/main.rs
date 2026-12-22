//! Offline search on public evidence. Pikapro alone adjudicates matches.
#[path = "../../../crates/porygon/examples/arena.rs"]
mod arena;
mod allocation;
mod clock;
mod continuations;
mod distill;
mod forecast;
#[cfg(porygon_leaf)]
mod leaf;
#[cfg(porygon_leaf)]
mod shared;
mod reanalysis;
mod intervention;
mod interrupt;
mod posterior;
mod population;
#[cfg(porygon_leaf)]
mod random;
#[cfg(test)]
mod tests;

use clock::read_clock;
use pikapro::{BattleRng, Choice, Format, Investment, LegalActions, PokemonSet, Request, SlotAction,
    data::{AbilityId, ItemId, MoveId, SpeciesId, Stat, Type, TypeSet}, state::SideCondition as C};
use pikapro_view::{ItemState, MonView, OwnMoves, OwnOverlay, PlayerView, PublicSide, PublicVolatiles as V, StatusKind};
use poke_engine::{choices::{Choices, MOVES}, engine::state::{MoveChoice as Action, PokemonVolatileStatus as Vol},
    mcts::perform_mcts, state::{LastUsedMove, Pokemon, PokemonIndex as Index, PokemonMoveIndex as Slot,
        PokemonStatus as Status, PokemonType as Element, Side, State}};
use porygon::{Teams, agent::Agent, contract::Fnv1a, exchange::Exchange, shard::hex};
use std::{collections::HashMap, time::{Duration, Instant}};

const SLOTS: [Slot;4] = [Slot::M0, Slot::M1, Slot::M2, Slot::M3];
const PARTY: [Index;6] = [Index::P0,Index::P1,Index::P2,Index::P3,Index::P4,Index::P5];

fn norm(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_uppercase()
}

fn element(ty: Type) -> Option<Element> {
    let e = format!("{ty:?}").parse().ok()?;
    (e != Element::TYPELESS).then_some(e)
}

fn types(pair: TypeSet) -> Option<(Element, Element)> {
    Some((element(pair.primary)?, match pair.secondary {
        Some(t) => element(t)?, None => Element::TYPELESS,
    }))
}

fn status(kind: StatusKind) -> Status {
    match kind {
        StatusKind::None => Status::NONE, StatusKind::Burn => Status::BURN,
        StatusKind::Paralysis => Status::PARALYZE, StatusKind::Freeze => Status::FREEZE,
        StatusKind::Sleep => Status::SLEEP, StatusKind::Poison => Status::POISON,
        StatusKind::Toxic => Status::TOXIC,
    }
}

fn build(species: SpeciesId, ability: AbilityId, item: Option<ItemId>, moves: &[MoveId],
         tera: Type, used: Option<Type>) -> Option<Pokemon> {
    let dex = Format::gen9_ou().dex;
    let data = dex.species(species);
    let mut p = Pokemon::default();
    p.id = norm(data.name).parse().ok()?;
    p.ability = norm(dex.ability(ability).name).parse().ok()?;
    if p.id == poke_engine::pokemon::PokemonName::NONE ||
        p.ability == poke_engine::engine::abilities::Abilities::NONE { return None; }
    p.base_ability = p.ability;
    if let Some(item) = item {
        p.item = norm(dex.item(item).name).parse().ok()?;
        if p.item == poke_engine::engine::items::Items::UNKNOWNITEM {
            eprintln!("unmodeled item {}", dex.item(item).name);
        }
    }
    p.types = types(data.types)?;
    p.base_types = p.types;
    p.tera_type = element(used.unwrap_or(tera))?;
    p.terastallized = used.is_some();
    p.weight_kg = f32::from(data.weight_hg)/10.;
    for (slot, &id) in SLOTS.iter().zip(moves) {
        let data = dex.move_(id);
        let key = norm(data.name).parse().ok()?;
        if key == Choices::NONE { return None; }
        let m = &mut p.moves[slot];
        m.id = key;
        m.choice = MOVES.get(&key)?.clone();
        m.pp = data.pp as i8;
    }
    Some(p)
}

fn compatible(m: &MonView, s: &PokemonSet) -> bool {
    m.level == s.level && m.moves.iter().all(|x| s.moves.contains(&x.id)) &&
        m.own_item.of(m.item).is_none_or(|item| Some(item) == s.item) &&
        m.base_ability.known().is_none_or(|a| a == s.ability) &&
        m.tera_type.is_none_or(|t| Some(t) == s.tera_type)
}

fn enemy(mon: &MonView, set: &PokemonSet) -> Option<Pokemon> {
    let dex = Format::gen9_ou().dex;
    let data = dex.species(mon.species);
    let item = match mon.item {
        ItemState::Unknown => set.item,
        ItemState::Known(i) => Some(i),
        ItemState::NoItem | ItemState::Gone { .. } => None,
    };
    let mut p = build(mon.species, mon.ability.known().unwrap_or(set.ability), item,
        &set.moves, set.tera_type.unwrap_or(data.types.primary), mon.tera_type)?;
    let Investment::Evs { evs, ivs } = set.investment else { return None };
    let stat = |s| pikapro::stats::calc_stat(s, data.base_stats[s], ivs[s], evs[s], mon.level, set.nature) as i16;
    p.level = mon.level as i8;
    p.maxhp = stat(Stat::Hp);
    p.hp = if mon.is_fainted() { 0 } else if mon.hp.is_known() {
        (i32::from(mon.hp.hp)*i32::from(p.maxhp)/i32::from(mon.hp.max)).max(1) as i16
    } else { p.maxhp };
    p.attack = stat(Stat::Atk);
    p.defense = stat(Stat::Def);
    p.special_attack = stat(Stat::SpA);
    p.special_defense = stat(Stat::SpD);
    p.speed = stat(Stat::Spe);
    p.status = status(mon.status);
    p.sleep_turns = if mon.status == StatusKind::Sleep { mon.status_turns.min(3) as i8 } else { 0 };
    Some(p)
}

fn party(own: &mut Side, overlay: &OwnOverlay) -> Option<()> {
    if overlay.mons.len()!=6 { return None; }
    for (i, m) in overlay.mons.iter().enumerate() {
        let mut p = build(m.species, m.ability, m.item, &m.moves, m.tera_type, m.terastallized)?;
        p.level = m.level as i8;
        p.hp = m.hp as i16;
        p.maxhp = m.max_hp as i16;
        p.status = status(m.status);
        [p.attack,p.defense,p.special_attack,p.special_defense,p.speed] = m.stats.map(|x| x as i16);
        if i == 0 && let Some(a) = overlay.active[0] && let OwnMoves::Moves(moves) = a.moves {
            if moves.len() != m.moves.len() { return None; }
            for (j, request) in moves.iter().enumerate() {
                if request.id != m.moves[j] { return None; }
                p.moves[&SLOTS[j]].pp = request.pp as i8;
                p.moves[&SLOTS[j]].disabled = request.disabled;
            }
        }
        own.pokemon.pkmn[i] = p;
    }
    Some(())
}

fn field(state: &mut State, view: &PlayerView<'_>) -> Option<()> {
    let field = &view.public.field;
    if let Some(weather) = field.weather {
        state.weather.weather_type = format!("{weather:?}").parse().ok()?;
        state.weather.turns_remaining = 5u8.saturating_sub(field.weather_turns).max(1) as i8;
    }
    if let Some(terrain) = field.terrain {
        state.terrain.terrain_type = format!("{terrain:?}terrain").parse().ok()?;
        state.terrain.turns_remaining = 5u8.saturating_sub(field.terrain_turns).max(1) as i8;
    }
    if let Some(turns) = field.pseudo_weather(pikapro::event::FieldEffect::TrickRoom) {
        state.trick_room.active = true;
        state.trick_room.turns_remaining = 5u8.saturating_sub(turns).max(1) as i8;
    }
    Some(())
}

fn conditions(side: &mut Side, public: &PublicSide) {
    let c = &mut side.side_conditions;
    let duration = |kind, turns: u8| {
        let shown = public.condition(kind);
        if shown.layers == 0 { 0 } else { turns.saturating_sub(shown.turns).max(1) as i8 }
    };
    c.stealth_rock = public.condition(C::StealthRock).layers as i8;
    c.sticky_web = public.condition(C::StickyWeb).layers as i8;
    c.toxic_spikes = public.condition(C::ToxicSpikes).layers as i8;
    c.spikes = public.condition(C::Spikes).layers as i8;
    c.reflect = duration(C::Reflect, 5);
    c.light_screen = duration(C::LightScreen, 5);
    c.aurora_veil = duration(C::AuroraVeil, 5);
    c.tailwind = duration(C::Tailwind, 4);
    let active = &public.slots[0];
    c.protect = active.counters.protect_chain.min(6) as i8;
    if let Some((_, mon)) = public.active(0) && mon.status == StatusKind::Toxic {
        c.toxic_count = mon.status_turns.min(15) as i8;
    }
    if let Some(pair) = active.types.and_then(types) { side.get_active().types = pair; }
    [side.attack_boost, side.defense_boost, side.special_attack_boost, side.special_defense_boost,
        side.speed_boost, side.accuracy_boost, side.evasion_boost] = active.boosts;
    if let Some(id) = active.encore_move.or(active.last_move) {
        let name = norm(Format::gen9_ou().dex.move_(id).name);
        if let Some(&slot) = SLOTS.iter().find(|&i| side.get_active_immutable().moves[i].id.to_string() == name) {
            side.last_used_move = LastUsedMove::Move(slot);
            if active.encore_move.is_some() {
                side.volatile_statuses.insert(Vol::ENCORE);
                side.volatile_status_durations.encore = active.counters.encore_turns.min(2) as i8;
            }
        }
    }
    side.volatile_status_durations.taunt = active.counters.taunt_turns.min(2) as i8;
    side.volatile_status_durations.confusion = active.counters.confusion_checks.min(4) as i8;
    for (bit, effect) in [(V::SUBSTITUTE, Vol::SUBSTITUTE), (V::LEECH_SEED, Vol::LEECHSEED),
        (V::MUST_RECHARGE, Vol::MUSTRECHARGE),
        (V::CONFUSION, Vol::CONFUSION), (V::TAUNT, Vol::TAUNT)] {
        if active.volatiles.0 & bit != 0 { side.volatile_statuses.insert(effect); }
    }
    if active.volatiles.0 & V::SUBSTITUTE != 0 { side.substitute_health = side.get_active_immutable().maxhp/4; }
}

fn restrict_replies(foe: &mut Side, public: &PublicSide) {
    use poke_engine::engine::items::Items;
    let active = &public.slots[0];
    let mon = foe.get_active();
    let choice = matches!(mon.item, Items::CHOICESCARF | Items::CHOICESPECS | Items::CHOICEBAND);
    let dex = Format::gen9_ou().dex;
    let locked = active.choice_move.filter(|_| choice).map(|id| norm(dex.move_(id).name));
    let disabled = active.disabled_move.map(|id| norm(dex.move_(id).name));
    if locked.is_none() && disabled.is_none() { return; }
    for slot in &SLOTS {
        let m = &mut mon.moves[slot];
        let name = m.id.to_string();
        m.disabled |= locked.as_ref().is_some_and(|id| *id != name) || disabled.as_ref() == Some(&name);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Policy {
    Visits,
    Visits21k,
    Visits22k,
    PacedVisits(u32),
    Wide(u32),
    Systematic(u32),
    Inference(posterior::Model),
    SmallPrior,
    HeuristicFallback,
    ExchangeOnly,
    BudgetedVisits(u32),
    Values,
    Deep,
    Race,
    Broad,
    Stratified,
    Advice,
}

impl Policy {
    fn budget(self) -> (usize, u32) {
        match self {
            Self::Visits | Self::Visits21k | Self::Visits22k | Self::Inference(_) | Self::SmallPrior | Self::HeuristicFallback
            | Self::Values | Self::Stratified | Self::Advice => (5, 4000),
            Self::ExchangeOnly => (0, 0),
            Self::BudgetedVisits(iterations) => (5, iterations),
            Self::PacedVisits(batches) | Self::Wide(batches) | Self::Systematic(batches) => (5, batches / 3 * 1000),
            Self::Deep => (2, 10000),
            Self::Race => (7, 2000),
            Self::Broad => (10, 2000),
        }
    }

    fn iterations(self, index: usize) -> u32 {
        match self {
            Self::Visits21k if index == 2 => 5000,
            Self::PacedVisits(batches) | Self::Wide(batches) | Self::Systematic(batches) => {
                let slot = match index { 1 => 0, 3 => 1, 4 => 2, _ => return 0 };
                (batches / 3 + u32::from(slot < batches % 3)) * 1000
            }
            Self::Visits22k | Self::Inference(_) | Self::SmallPrior | Self::HeuristicFallback if matches!(index, 1 | 3) => 5000,
            Self::Race if index >= 4 => 4000,
            _ => self.budget().1.div_ceil(1000) * 1000,
        }
    }

    fn limit(self, index: usize) -> (Duration, u32) {
        match self.iterations(index) {
            0 => (Duration::from_millis(5), 0),
            n => (Duration::ZERO, n),
        }
    }

    fn weight(self, node: &poke_engine::mcts::MctsSideResult, iterations: u32) -> f64 {
        match self {
            Self::Visits | Self::Visits21k | Self::Visits22k | Self::Inference(_) | Self::SmallPrior | Self::HeuristicFallback
            | Self::PacedVisits(_) | Self::Wide(_) | Self::Systematic(_) | Self::BudgetedVisits(_) | Self::Deep | Self::Stratified | Self::Advice => {
                f64::from(node.visits) / f64::from(iterations.max(1))
            }
            Self::Values | Self::Race | Self::Broad => f64::from(node.average_score()),
            Self::ExchangeOnly => unreachable!("no search samples"),
        }
    }
}

fn systematic(size: usize, count: usize, offset: usize, draw: usize) -> usize {
    (offset + draw * size) % (count * size) / count
}

const SEARCH_BUDGET: Duration = Duration::from_millis(60);

struct Projection {
    policy: Policy,
    #[cfg(porygon_leaf)]
    guarded: bool,
    allocation: Option<allocation::Allocation>,
    forecast: Option<distill::value::Forecast>,
    #[cfg(porygon_leaf)]
    leaf: Option<leaf::Evaluator>,
    #[cfg(porygon_leaf)]
    replies: Option<distill::replies::live::Filter>,
    #[cfg(porygon_leaf)]
    joint: Option<shared::Joint>,
    judge: Option<porygon::student::Student>,
    prior: HashMap<SpeciesId, Vec<PokemonSet>>,
    completion: Option<population::completion::Bank>,
    posterior: Option<(posterior::Pool, posterior::Model)>,
    fallback: Exchange,
    reserve: Option<arena::lead::Lead>,
    name: String,
}

impl Projection {
    fn new(policy: Policy) -> Result<Self, String> {
        let wide = matches!(policy,Policy::Wide(_) | Policy::Systematic(_));
        let count = match policy {
            Policy::SmallPrior => 1024,
            Policy::ExchangeOnly => 0,
            Policy::Wide(_) | Policy::Systematic(_) => 65536,
            _ => 4096,
        };
        let mut prior = posterior::support::sets(&Teams::gen9ou_sets()?,count,wide)?;
        if policy == Policy::Stratified {
            for pool in prior.values_mut() {
                pool.sort_by_cached_key(|s| {
                    let mut moves = s.moves;
                    moves.sort();
                    (s.item, s.ability, s.tera_type, moves.to_vec())
                });
            }
        }
        let fallback = Exchange::decode(include_str!("../../../crates/porygon/tests/fixtures/exchange48.txt"))?;
        let mut id = Fnv1a::new();
        id.write(include_bytes!("main.rs"));
        id.write(include_bytes!("clock.rs"));
        id.write(include_bytes!("../Cargo.lock"));
        id.write(include_bytes!("../Cargo.toml"));
        #[cfg(porygon_leaf)]
        {
            id.write(include_bytes!("../leaf/dependency.patch"));
            id.write(include_bytes!("../../../poke-engine/src/mcts.rs"));
        }
        id.write(fallback.name().as_bytes());
        id.write(include_bytes!("posterior/support.rs"));
        let posterior = match policy {
            Policy::Inference(model) => Some(model),
            Policy::Wide(_) | Policy::Systematic(_) => Some(posterior::Model::Calibrated),
            _ => None,
        }.map(|model| {
            id.write(include_bytes!("posterior.rs"));
            (posterior::Pool::new(&prior),model)
        });
        Ok(Self { policy, prior, completion: None, posterior, fallback, reserve: None, judge: None, allocation: None, forecast: None,
            #[cfg(porygon_leaf)]
            guarded: false,
            #[cfg(porygon_leaf)]
            leaf: None,
            #[cfg(porygon_leaf)]
            replies: None,
            #[cfg(porygon_leaf)]
            joint: None,
            name: format!("projection-{policy:?}-{}", hex(&id.digest())) })
    }

    fn sample(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng,
              offsets: &mut [usize; 6], draw: usize) -> Option<State> {
        if view.foe_side().mons.len() != 6 { return None; }
        if self.reserve.is_some() && self.completion.is_none() && view.foe_side().mons.iter()
            .any(|m| !self.prior.contains_key(&m.details_species)) { return None; }
        let mut state = State::default();
        state.team_preview = matches!(legal.request(), Request::TeamPreview { .. });
        let own = &mut state.side_one;
        party(own,view.own)?;
        own.force_switch = matches!(legal.request(), Request::ForceSwitch { .. }) && own.get_active_immutable().hp > 0;
        let foe = &mut state.side_two;
        let completed = match &self.completion {
            Some(bank) => Some(bank.draw(&self.prior,view.foe_side(),rng)?),
            None => None,
        };
        for (i, m) in view.foe_side().mons.iter().enumerate() {
            if let Some(team) = &completed {
                foe.pokemon.pkmn[i] = enemy(m,&team.sets[i])?;
                continue;
            }
            let sets = self.prior.get(&m.details_species)?;
            if let Some((pool,model)) = &self.posterior {
                let active = legal.request()==Request::Move && view.foe_side().slots[0].row==Some(i as u8);
                let index = match self.policy {
                    Policy::Wide(_) | Policy::Systematic(_) => {
                        let phase = || {
                            if matches!(self.policy,Policy::Systematic(_)) {
                                if draw==0 { offsets[i] = rng.next_u32() as usize; }
                                posterior::quantile(offsets[i] as u32,draw)
                            } else { posterior::quantile(rng.next_u32(),0) }
                        };
                        Some(pool.at(view,m,active.then_some(*model),phase)?)
                    }
                    _ if active => Some(pool.draw(*model,view,rng)?),
                    _ => None,
                };
                if let Some(index) = index {
                    foe.pokemon.pkmn[i] = enemy(m,sets.get(index)?)?;
                    continue;
                }
            }
            let compatible: Vec<_> = sets.iter().filter(|s| compatible(m, s)).collect();
            if compatible.is_empty() { return None; }
            let set = if self.policy == Policy::Stratified {
                let count = self.policy.budget().0;
                if draw == 0 {
                    offsets[i] = rng.random((count * compatible.len()) as u32) as usize;
                }
                compatible[systematic(compatible.len(), count, offsets[i], draw)]
            } else { rng.sample(&compatible) };
            foe.pokemon.pkmn[i] = enemy(m, set)?;
        }
        if !state.team_preview {
            foe.active_index = PARTY[view.foe_side().active(0)?.0 as usize];
            conditions(own, view.my_side());
            conditions(foe, view.foe_side());
            restrict_replies(foe, view.foe_side());
            field(&mut state,view)?;
        }
        state.set_conditional_mechanics();
        Some(state)
    }
}

fn map(action: Action, legal: &LegalActions) -> Option<Choice> {
    if matches!(legal.request(), Request::TeamPreview { bring: 6 }) {
        let Action::Switch(i) = action else { return None };
        let mut order = [0,1,2,3,4,5];
        order[..=i as usize].rotate_right(1);
        return Some(Choice::team(&order));
    }
    legal.slot(0).iter().find_map(|&slot| {
        let same = match (slot, action) {
            (SlotAction::Switch(i), Action::Switch(j)) => i == j as u8,
            (SlotAction::Move { index, gimmick, .. }, Action::Move(i)) => index == i as u8 && gimmick.is_none(),
            (SlotAction::Move { index, gimmick, .. }, Action::MoveTera(i)) => index == i as u8 && gimmick.is_some(),
            _ => false,
        };
        same.then_some(Choice::single(slot))
    })
}

fn finalists(scores: &mut Vec<(Action, f64)>) {
    scores.sort_by(|a,b| b.1.total_cmp(&a.1));
    scores.truncate(3);
}

fn close_alternative(best: f64, suggested: f64) -> bool {
    suggested > 0. && suggested >= 0.8 * best
}

impl Projection {
    fn rank(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Vec<(Action, f64)>> {
        self.rank_observed(v, legal, rng, |_| {}, None)
    }

    fn rank_observed(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng,
                     observe: impl FnMut(&poke_engine::mcts::MctsResult),
                     record: Option<&mut Vec<forecast::Sample>>) -> Option<Vec<(Action, f64)>> {
        let mut offsets = [0;6];
        self.rank_from(v,legal,rng,observe,record,|rng,i| self.sample(v,legal,rng,&mut offsets,i))
    }

    fn rank_from(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng,
                 mut observe: impl FnMut(&poke_engine::mcts::MctsResult),
                 mut record: Option<&mut Vec<forecast::Sample>>,
                 mut sample: impl FnMut(&mut BattleRng,usize) -> Option<State>) -> Option<Vec<(Action,f64)>> {
        if matches!(legal.request(), Request::Move) && !matches!(v.own.active[0]?.moves, OwnMoves::Moves(_)) {
            return None;
        }
        #[cfg(porygon_leaf)]
        if legal.request()==Request::Move && let Some(filter) = &self.replies {
            return filter.rank(self,v,legal,rng,observe,sample);
        }
        let mut scores: Vec<(Action, f64)> = Vec::new();
        let start = Instant::now();
        let mut samples = 0;
        let mut plan = self.allocation.as_ref().and_then(|a| a.begin(legal.request()));
        let count = self.policy.budget().0 + plan.as_ref().map_or(0, allocation::Plan::extra);
        for index in 0..count {
            if samples > 0 && start.elapsed() >= SEARCH_BUDGET { break; }
            let mut state = sample(rng,index)?;
            let (mut ours, theirs) = state.root_get_all_options();
            ours.retain(|&a| map(a, legal).is_some());
            let final_round = self.policy == Policy::Race && index >= 4;
            if final_round {
                if index == 4 { finalists(&mut scores); }
                ours.retain(|a| scores.iter().any(|(b, _)| a == b));
            }
            if ours.is_empty() || theirs.is_empty() { return None; }
            let slot = if plan.is_some() && index >= 5 { index-2 } else { index };
            let (time, work) = self.policy.limit(slot);
            #[cfg(porygon_leaf)]
            let work = work + self.leaf.as_ref().map_or(0,|model| model.extra(v.public.turn,slot));
            let root = record.as_ref().map(|_| state.clone());
            let result = self.search(&mut state, ours, theirs, time, work, start);
            if let (Some(root), Some(rows)) = (root, record.as_deref_mut()) {
                rows.push(forecast::Sample::new(root, &result));
            }
            if matches!(self.policy, Policy::Visits21k | Policy::Visits22k | Policy::PacedVisits(_)
                | Policy::Wide(_) | Policy::Systematic(_) | Policy::Inference(_) | Policy::SmallPrior | Policy::HeuristicFallback) {
                if !self.counted(result.iteration_count,work,start) { break; }
            }
            samples += 1;
            observe(&result);
            let done = plan.as_mut().is_some_and(|p| p.observe(index, &result, v, legal, rng));
            for node in result.s1 {
                let weight = self.policy.weight(&node, result.iteration_count);
                if let Some(entry) = scores.iter_mut().find(|x| x.0 == node.move_choice) {
                    entry.1 += weight;
                } else { scores.push((node.move_choice, weight)); }
            }
            if done { break; }
        }
        eprintln!("samples {samples}");
        Some(scores)
    }

    fn counted(&self, actual: u32, work: u32, _start: Instant) -> bool {
        #[cfg(porygon_leaf)]
        let expired = self.guarded && _start.elapsed()>=SEARCH_BUDGET;
        #[cfg(not(porygon_leaf))]
        let expired = false;
        if expired {
            assert!(actual.is_multiple_of(100) && (work==0 || actual<=work), "invalid guarded batch");
            eprintln!("projection_cutoff {actual} {work}");
            if actual==0 { return false; }
        } else {
            assert!(actual>0 && actual.is_multiple_of(1000) && (work==0 || actual==work), "donor iteration drift");
        }
        eprintln!("projection_iterations {actual}");
        true
    }

    fn search(&self, state: &mut State, ours: Vec<Action>, theirs: Vec<Action>,
              time: Duration, work: u32, _start: Instant) -> poke_engine::mcts::MctsResult {
        #[cfg(porygon_leaf)]
        if self.guarded {
            return poke_engine::mcts::perform_mcts_with_eval(state,ours,theirs,time,work,
                &poke_engine::engine::evaluate::evaluate,None,Some(&|| _start.elapsed()>=SEARCH_BUDGET));
        }
        #[cfg(porygon_leaf)]
        if let Some(model) = &self.leaf {
            return model.search(state, ours, theirs, time, work);
        }
        perform_mcts(state, ours, theirs, time, work)
    }

    fn choose(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng,
              observe: impl FnMut(&poke_engine::mcts::MctsResult)) -> Option<Choice> {
        #[cfg(porygon_leaf)]
        if let Some(joint) = &self.joint { return joint.choose(self,v,legal,rng); }
        let mut samples = Vec::new();
        let model = self.forecast.as_ref().filter(|_| matches!(legal.request(), Request::Move | Request::ForceSwitch { .. }));
        let scores = self.rank_observed(v, legal, rng, observe, model.map(|_| &mut samples))?;
        if let Some(model) = model && let Some(action) = forecast::choose(&scores, &samples, model) {
            return map(action, legal);
        }
        let best = scores.iter().max_by(|a,b| a.1.total_cmp(&b.1))?;
        let leader = map(best.0, legal)?;
        if let Some(judge) = &self.judge
            && let Some(mask) = continuations::shortlist(&scores, legal)
            && porygon::student::Example::new(v, &mask, leader).is_some()
        {
            let decision = judge.decide(v, &mask, &mut rng.clone());
            if decision == Some(Choice::single(mask.slot(0)[1])) {
                eprintln!("paired override");
                return decision;
            }
            eprintln!("paired retain");
        }
        if self.policy == Policy::Advice && matches!(legal.request(), Request::Move | Request::ForceSwitch { .. })
            && scores.iter().any(|&(a, score)| a != best.0 && close_alternative(best.1, score))
            && let Some(suggested) = self.fallback.decide(v, legal, &mut rng.clone())
            && suggested != leader
            && scores.iter().any(|&(a, score)| close_alternative(best.1, score) && map(a, legal) == Some(suggested))
        {
            eprintln!("advice accepted");
            return Some(suggested);
        }
        Some(leader)
    }
}

impl Projection {
    fn select(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng,
              observe: impl FnMut(&poke_engine::mcts::MctsResult)) -> Option<(Choice, bool)> {
        if !matches!(legal.request(), Request::TeamPreview { .. }) && legal.slot(0).len() == 1 {
            return Some((Choice::single(legal.slot(0)[0]), false));
        }
        if let Some(c) = self.choose(v, legal, rng, observe) {
            eprintln!("searched {:?}", legal.request());
            return Some((c, true));
        }
        eprintln!("fallback {:?}", legal.request());
        if let Some(reserve) = &self.reserve { return reserve.decide(v,legal,rng).map(|choice| (choice,false)); }
        match self.policy {
            Policy::HeuristicFallback => porygon::agents::Heuristic.decide(v, legal, rng),
            _ => self.fallback.decide(v, legal, rng),
        }.map(|choice| (choice, false))
    }
}

impl Agent for Projection {
    fn name(&self) -> &str { &self.name }
    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        reanalysis::checkpoint();
        let start = read_clock(libc::CLOCK_PROCESS_CPUTIME_ID)?;
        let choice = self.select(v, legal, rng, |_| {}).map(|(choice, _)| choice);
        let cost = read_clock(libc::CLOCK_PROCESS_CPUTIME_ID)?.checked_sub(start)?;
        eprintln!("projection_cpu_ns {}", cost.as_nanos());
        choice
    }
}

fn pace(text: &str) -> Result<Policy, &'static str> {
    batches(text).map(Policy::PacedVisits)
}

fn batches(text: &str) -> Result<u32, &'static str> {
    match text.parse() {
        Ok(n @ 3..=30) => Ok(n),
        _ => Err("paced search requires 3 to 30 fixed batches"),
    }
}

fn visit_budget(text: &str) -> Result<Policy, &'static str> {
    match text.parse::<u32>() {
        Ok(iterations @ 1..=10000) => Ok(Policy::BudgetedVisits(iterations)),
        _ => Err("visits requires 1 to 10000 iterations per sample"),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().len() == 1 || std::env::args_os().any(|a| a == "--help" || a == "-h") {
        #[cfg(porygon_leaf)]
        println!("{}\n{}",random::HELP,random::matches::HELP);
        println!("{}",population::HELP);
        println!("porygon-search projection OPPONENT SAMPLE_MS CAP_MS FIRST PAIRS OUT
porygon-search guided-reuse|guided-seeds OPPONENT SAMPLE_MS CAP_MS FIRST PAIRS OUT
  Meter guided strategies in process CPU nanoseconds per request, including waits and retries.
  Example: porygon-search guided-seeds simple 5 250 422707200 2 trial
Set PORYGON_SEARCH to visits (default), values, deep, broad, race, stratified, advice or paired:MODEL.
Use visits:N for five samples with a threshold of N (1 to 10000, rounded up to 1000).
Use paced-visits:N for five samples. Samples 1 and 3 each use 5 ms.
Split N fixed batches (3 to 30, each 1000 iterations) evenly over samples 2, 4 and 5, earlier first.
Use forecast-visits:N or static-visits:N for one-turn reply scoring with the Visits or calibrated model.
Use confidence-visits or distilled-visits to reallocate the last two fixed samples inside a game.
Append :N to either allocation policy to set fixed batches as in paced-visits:N (default 11).
Example: PORYGON_SEARCH=distilled-visits porygon-search projection simple 5 250 462028800 2 trial
Use visits-21k for up to five samples of 4000, 4000, 5000, 4000 and 4000 iterations.
Use visits-22k for up to five samples of 4000, 5000, 4000, 5000 and 4000 iterations.
Controls for visits-22k: small-prior uses 1024 teams, heuristic-fallback changes unsupported decisions,
exchange-only skips search and uses Exchange48 on all non-forced decisions.
wide-sets:N and systematic-sets:N use the displayed 65536-team prior and calibrated active sets.
Both use paced Visits budgets. The latter rotates five equally spaced draws per foe.
Example: PORYGON_SEARCH=systematic-sets:10 porygon-search projection simple 5 250 655360000 2 trial
uniform-sets and calibrated-sets use visits-22k with uniform or fitted active foe set weights on move requests.
Example: PORYGON_SEARCH=calibrated-sets porygon-search projection simple 5 250 373555200 2 trial
{}
{}
{}
{}
porygon-search collect DIR... > rows
porygon-search transfer V7_DIR... > comparison.tsv
porygon-search stability V7_DIR... > repeats.tsv
porygon-search redraw REPEATS V7_DIR... > reversals.tsv
porygon-search relabel REPEATS V7_DIR... > targets.tsv
porygon-search fit-search value|policy TARGETS V7_DIR... > model
porygon-search score-search MODEL TRANSFER V7_DIR... > decisions.tsv
porygon-search fit-pairs one|eight ROWS DIR... > model
Example: PORYGON_SEARCH=values porygon-search projection v4:prior 5 250 252313600 2 trial", reanalysis::HELP, intervention::HELP, posterior::HELP, distill::HELP);
        #[cfg(porygon_leaf)]
        println!("{}\n{}\n{}", leaf::HELP,distill::replies::live::HELP,shared::HELP);
        return Ok(());
    }
    #[cfg(porygon_leaf)]
    if std::env::args().nth(1).as_deref()==Some("random-match") {
        return Ok(random::matches::run(&std::env::args().skip(2).collect::<Vec<_>>())?);
    }
    #[cfg(porygon_leaf)]
    if std::env::args().nth(1).as_deref()==Some("random-open") {
        return Ok(random::run(&std::env::args().skip(2).collect::<Vec<_>>())?);
    }
    if std::env::args().nth(1).as_deref()==Some("population") {
        return Ok(population::run(&std::env::args().skip(2).collect::<Vec<_>>())?);
    }
    if std::env::args().nth(1).as_deref() == Some("distill") {
        return distill::run(&std::env::args().skip(2).collect::<Vec<_>>());
    }
    if std::env::args().nth(1).as_deref() == Some(intervention::COMMAND) {
        let args = std::env::args_os().skip(2).collect::<Vec<_>>();
        let [train, holdout] = args.as_slice() else {
            eprintln!("{}", intervention::HELP);
            std::process::exit(2);
        };
        return intervention::run(train.as_ref(), holdout.as_ref());
    }
    if matches!(std::env::args().nth(1).as_deref(), Some(posterior::COMMAND | "support")) {
        if std::env::args_os().len() != 2 {
            eprintln!("{}", posterior::HELP);
            std::process::exit(2);
        }
        return if std::env::args().nth(1).as_deref() == Some("support") {
            posterior::support::run()
        } else { posterior::run() };
    }
    if std::env::args().nth(1).as_deref() == Some(reanalysis::COMMAND) {
        let Some(selected) = reanalysis::range(&std::env::args().skip(2).collect::<Vec<_>>()) else {
            eprintln!("{}", reanalysis::HELP);
            std::process::exit(2);
        };
        return reanalysis::run(selected);
    }
    if matches!(std::env::args().nth(1).as_deref(), Some("collect" | "transfer" | "stability" | "redraw" | "fit-pairs" | "relabel" | "fit-search" | "score-search")) {
        return continuations::run(std::env::args().skip(1).collect());
    }
    if std::env::args().skip(1).take(2).any(|s| s == "projection") {
        if let Ok(mode) = std::env::var("PORYGON_SEARCH")
            && let Some(path) = mode.strip_prefix("paired:")
        {
            let mut agent = Projection::new(Policy::Visits)?;
            let judge = porygon::student::Student::decode(&std::fs::read_to_string(path)?)?;
            let mut id = Fnv1a::new();
            id.write(include_bytes!("continuations.rs"));
            id.write(include_bytes!("../../../crates/porygon/examples/arena/pair.rs"));
            id.write(judge.name().as_bytes());
            agent.name.push_str(&format!("-paired-{}", hex(&id.digest())));
            agent.judge = Some(judge);
            return arena::run(Some(Box::new(agent)), None);
        }
        let policy = match std::env::var("PORYGON_SEARCH").as_deref() {
            Ok("visits") | Err(std::env::VarError::NotPresent) => Policy::Visits,
            Ok("visits-21k") => Policy::Visits21k,
            Ok(text) if text.starts_with("paced-visits:") => pace(&text[13..])?,
            Ok(text) if text.starts_with("reserve-visits:") => {
                return arena::run(Some(Box::new(population::engine(text)?)),None);
            }
            Ok("visits-22k") => Policy::Visits22k,
            Ok(mode) if matches!(mode.split(':').next(), Some("confidence-visits" | "distilled-visits")) => {
                let agent = allocation::engine(mode)?;
                return arena::run(Some(Box::new(agent)), None);
            }
            Ok(mode) if matches!(mode.split(':').next(), Some("forecast-visits" | "static-visits")) => {
                return arena::run(Some(Box::new(forecast::engine(mode)?)), None);
            }
            #[cfg(porygon_leaf)]
            Ok(mode) if matches!(mode.split(':').next(),Some("complete-replies" | "complete-visits")) => {
                return arena::run(Some(Box::new(population::completion::guarded(mode)?)),None);
            }
            #[cfg(porygon_leaf)]
            Ok(mode) if mode.starts_with("guarded-") => {
                return arena::run(Some(Box::new(distill::replies::live::guarded(mode)?)),
                    Some(|| read_clock(libc::CLOCK_PROCESS_CPUTIME_ID)));
            }
            #[cfg(porygon_leaf)]
            Ok(mode) if matches!(mode.split(':').next(),Some("raw-replies" | "fitted-replies")) => {
                return arena::run(Some(Box::new(distill::replies::live::engine(mode)?)), None);
            }
            #[cfg(porygon_leaf)]
            Ok(mode) if matches!(mode.split(':').next(),Some("joint-visits" | "prior-visits")) => {
                return arena::run(Some(Box::new(shared::engine(mode)?)), None);
            }
            #[cfg(porygon_leaf)]
            Ok(mode) if leaf::accepts(mode) => {
                return arena::run(Some(Box::new(leaf::engine(mode)?)), None);
            }
            Ok(mode) if mode.starts_with("wide-sets:") => Policy::Wide(batches(&mode[10..])?),
            Ok(mode) if mode.starts_with("systematic-sets:") => Policy::Systematic(batches(&mode[16..])?),
            Ok("uniform-sets") => Policy::Inference(posterior::Model::Uniform),
            Ok("calibrated-sets") => Policy::Inference(posterior::Model::Calibrated),
            Ok("small-prior") => Policy::SmallPrior,
            Ok("heuristic-fallback") => Policy::HeuristicFallback,
            Ok("exchange-only") => Policy::ExchangeOnly,
            Ok(text) if text.starts_with("visits:") => visit_budget(&text[7..])?,
            Ok("values") => Policy::Values,
            Ok("deep") => Policy::Deep,
            Ok("race") => Policy::Race,
            Ok("broad") => Policy::Broad,
            Ok("stratified") => Policy::Stratified,
            Ok("advice") => Policy::Advice,
            _ => return Err("invalid PORYGON_SEARCH (see --help)".into()),
        };
        arena::run(Some(Box::new(Projection::new(policy)?)), None)
    } else if std::env::args().skip(1).take(2).any(|s| matches!(s.as_str(), "guided-reuse" | "guided-seeds")) {
        arena::run(None, Some(|| read_clock(libc::CLOCK_PROCESS_CPUTIME_ID)))
    } else { arena::main() }
}
