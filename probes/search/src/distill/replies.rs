use super::{BattleRng, Choice, LegalActions, PlayerView, Projection, Request, Result, interrupt};
use crate::{Action, Format, OwnMoves, PARTY, Side, SlotAction, State, compatible, conditions, enemy,
            norm, posterior::distribution, restrict_replies};
use pikapro::{Seed, data::MoveId};
use poke_engine::{engine::evaluate::evaluate, mcts::{MctsResult, perform_mcts_with_eval}};
use porygon::contract::splitmix64;
use std::{collections::BTreeMap, time::Duration};

pub(crate) mod live;
pub(super) mod allocation;
pub(super) mod marginal;
pub(super) mod capacity;
pub(crate) mod pressure;
pub(crate) mod switches;
mod report;
pub(super) use report::{refit,run};

const DRAWS: usize = 5;
const WORK: u32 = 1000;
const WIDTH: usize = 13;
const FULL: usize = 8;
type Row = [f64;WIDTH];

pub(super) fn read_linear<const N:usize>(values: &str) -> Option<crate::intervention::Model<N>> {
    let mut fields=values.split(' ');
    let mut number=||fields.next()?.parse::<f64>().ok().filter(|v|v.is_finite());
    let intercept=number()?;
    let mut slopes=[0.;N];
    for w in &mut slopes { *w=number()?; }
    fields.next().is_none().then_some(crate::intervention::Model {intercept,slopes})
}

#[derive(Clone,Debug,PartialEq,Eq,PartialOrd,Ord)]
enum Reply {
    Move(String,bool),
    Switch(String),
    Idle,
}

fn recorded(v: &PlayerView<'_>, choice: Choice) -> Option<Reply> {
    let dex = Format::gen9_ou().dex;
    let Choice::Actions([action,SlotAction::Pass]) = choice else { return None };
    match action {
        SlotAction::Move { index, gimmick, .. } => {
            let name = |id: MoveId| norm(dex.move_(id).name);
            let key = match v.own.active[0]?.moves {
                OwnMoves::Locked(id) => name(id),
                OwnMoves::Moves(moves) => name(moves.get(index as usize)?.id),
                OwnMoves::Struggle => "STRUGGLE".into(),
                OwnMoves::Recharge => return Some(Reply::Idle),
            };
            Some(Reply::Move(key,gimmick.is_some()))
        }
        SlotAction::Switch(pos) => Some(Reply::Switch(norm(dex.species(v.own.mons.get(pos as usize)?.species).name))),
        SlotAction::Pass => Some(Reply::Idle),
    }
}

fn projected(side: &Side, action: Action) -> Option<Reply> {
    match action {
        Action::Move(i) | Action::MoveTera(i) => {
            let id = side.get_active_immutable().moves[&i].id;
            Some(Reply::Move(id.to_string(),matches!(action,Action::MoveTera(_))))
        }
        Action::Switch(i) => Some(Reply::Switch(side.pokemon.pkmn[i as usize].id.to_string())),
        Action::None => Some(Reply::Idle),
        _ => None,
    }
}

fn masked(engine: &Projection, v: &PlayerView<'_>, full: &State, rng: &mut BattleRng) -> Option<State> {
    let public = v.my_side();
    if public.mons.len()!=6 { return None; }
    let mut state = State {
        weather: full.weather.clone(),
        terrain: full.terrain.clone(),
        trick_room: full.trick_room.clone(),
        side_two: full.side_two.clone(),
        ..State::default()
    };
    let masked = &mut state.side_one;
    for (i,mon) in public.mons.iter().enumerate() {
        let sets = engine.prior.get(&mon.details_species)?;
        let options: Vec<_> = sets.iter().filter(|s| compatible(mon,s)).collect();
        if options.is_empty() { return None; }
        let set = rng.sample(&options);
        masked.pokemon.pkmn[i] = enemy(mon,set)?;
    }
    masked.active_index = PARTY[public.active(0)?.0 as usize];
    conditions(masked,public);
    restrict_replies(masked,public);
    state.set_conditional_mechanics();
    Some(state)
}

#[derive(Default)]
struct Counts {
    support: usize,
    visits: u32,
    leads: usize,
    margin: f64,
}

impl Counts {
    fn features(&self) -> [f64;5] {
        let mass = self.visits as f64/(DRAWS as f64*f64::from(WORK));
        [mass, mass.sqrt(), mass.max(0.0001).ln()/4., self.leads as f64/DRAWS as f64,
         self.margin/self.support.max(1) as f64]
    }
}

#[derive(Default)]
struct Slate(BTreeMap<Reply,[Counts;2]>);

impl Slate {
    fn record(&mut self, side: &Side, result: &MctsResult, mode: usize) -> Option<()> {
        if result.iteration_count!=WORK || result.s2.iter().map(|m| m.visits).sum::<u32>()!=WORK {
            return None;
        }
        let best = result.s2.iter().map(|m| m.visits).max()?;
        let average = result.s2.iter().map(|m| f64::from(m.total_score)).sum::<f64>()/f64::from(WORK);
        for node in &result.s2 {
            let key = projected(side,node.move_choice)?;
            let counts = &mut self.0.entry(key).or_default()[mode];
            counts.support += 1;
            counts.visits += node.visits;
            counts.leads += usize::from(node.visits==best);
            counts.margin += f64::from(node.average_score())-average;
        }
        Some(())
    }

    fn features(self) -> Option<Forecast> {
        let mut actions = Vec::new();
        let mut rows = Vec::new();
        for (key,[full,hidden]) in self.0 {
            if full.support>DRAWS || hidden.support>DRAWS { return None; }
            let mut row = [0.;WIDTH];
            row[0] = f64::from(matches!(key,Reply::Move(_,true)));
            row[1] = f64::from(matches!(key,Reply::Switch(_)));
            row[2] = full.support as f64/DRAWS as f64;
            row[3..FULL].copy_from_slice(&full.features());
            row[FULL..].copy_from_slice(&hidden.features());
            actions.push(key);
            rows.push(row);
        }
        (!actions.is_empty()).then_some(Forecast { actions, rows })
    }
}

struct Forecast {
    actions: Vec<Reply>,
    rows: Vec<Row>,
}

fn pilot(full: &State, legal: &LegalActions, key: u64, i: usize) -> Option<(MctsResult,Option<u64>)> {
    let seed = Some(splitmix64(key ^ 0x5e9ff3d36f8ef130 ^ i as u64));
    let (mut mine,other) = full.root_get_all_options();
    mine.retain(|&m| crate::map(m,legal).is_some());
    if mine.is_empty() || other.is_empty() { return None; }
    let result = perform_mcts_with_eval(&mut full.clone(),mine,other,Duration::ZERO,WORK,&evaluate,seed,None);
    Some((result,seed))
}

fn preliminary(engine: &Projection, v: &PlayerView<'_>, legal: &LegalActions, key: u64,
    mut observe: impl FnMut(&State,&MctsResult,Option<u64>,&mut Slate) -> Option<()>) -> Option<Forecast> {
    if legal.request()!=Request::Move || !matches!(v.own.active[0]?.moves,OwnMoves::Moves(_)) { return None; }
    let mut slate = Slate::default();
    let mut worlds = BattleRng::new(Seed::fast(splitmix64(key)));
    for i in 0..DRAWS {
        interrupt::checkpoint();
        let full = engine.sample(v,legal,&mut worlds,&mut [0;6],i)?;
        let (result,seed) = pilot(&full,legal,key,i)?;
        slate.record(&full.side_two,&result,0)?;
        observe(&full,&result,seed,&mut slate)?;
    }
    slate.features()
}

fn predict(engine: &Projection, v: &PlayerView<'_>, legal: &LegalActions, key: u64) -> Option<Forecast> {
    let mut masks = BattleRng::new(Seed::fast(splitmix64(key ^ 0x6a3be241c9765df0)));
    preliminary(engine,v,legal,key,|full,_,seed,slate| {
        let mut hidden = masked(engine,v,full,&mut masks)?;
        let (mine,other) = hidden.root_get_all_options();
        if mine.is_empty() || other.is_empty() { return None; }
        let result = perform_mcts_with_eval(&mut hidden,mine,other,Duration::ZERO,WORK,&evaluate,seed,None);
        slate.record(&full.side_two,&result,1)
    })
}

struct Example {
    forecast: Forecast,
    target: Option<usize>,
}

impl Example {
    fn label(forecast: Forecast, played: &Reply) -> Self {
        let target = forecast.actions.iter().position(|x| x==played);
        Self { forecast, target }
    }

    fn metrics(&self, p: &[f64]) -> [f64;3] {
        let hit = self.target.map_or(0.,|j| p[j]);
        let best = p.iter().copied().fold(0.,f64::max);
        let loss = 1.-2.*hit+p.iter().map(|v| v*v).sum::<f64>();
        let share = if hit==best { 1./p.iter().filter(|&&x| x==best).count() as f64 } else { 0. };
        [loss,hit,share]
    }

    fn scores(&self, weights: &[Row;2]) -> [[f64;3];4] {
        let rows = &self.forecast.rows;
        let raw = |j: usize| rows.iter().map(|x| x[j]).collect::<Vec<f64>>();
        [raw(3),raw(FULL),distribution(&weights[0],rows),distribution(&weights[1],rows)].map(|p| self.metrics(&p))
    }
}

fn learn(examples: &[Example], width: usize) -> Row {
    fit_softmax(examples.iter().filter_map(|e|Some((e.forecast.rows.as_slice(),e.target?))),width)
}

pub(super) fn fit_softmax<'a,const N: usize>(
    examples: impl Iterator<Item=(&'a [[f64;N]],usize)> + Clone, width: usize,
) -> [f64;N] {
    let mut w = [0.;N];
    for epoch in 0..24 {
        interrupt::checkpoint();
        let rate = 0.04/f64::from(1+epoch).sqrt();
        for (rows,target) in examples.clone() {
            if rows.len()<2 { continue; }
            let p = distribution(&w,rows);
            for (j,v) in w.iter_mut().enumerate().take(width) {
                let average = rows.iter().zip(&p).map(|(x,y)| x[j]*y).sum::<f64>();
                *v += rate*(rows[target][j]-average-0.0005 * *v);
            }
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use pikapro::{Battle, BattleOptions, SideId};
    use pikapro_view::{OwnOverlay, PublicTracker};

    #[test]
    fn unseen_actions_still_cost_probability_and_ties_split_credit() {
        let x = Reply::Move("TOXIC".into(),false);
        let y = Reply::Move("TOXIC".into(),true);
        let mut row = [0.;WIDTH];
        row[3] = 0.5;
        row[FULL] = 0.5;
        let forecast = || Forecast { actions: vec![x.clone(),y.clone()], rows: vec![row,row] };
        let weights = [[0.;WIDTH];2];
        assert_eq!(Example::label(forecast(),&x).scores(&weights),[[0.5;3];4]);
        let missing = Example::label(forecast(),&Reply::Idle);
        assert_eq!(missing.scores(&weights),[[1.5,0.,0.];4]);
        assert_eq!(learn(&[missing],WIDTH),[0.;WIDTH]);
    }

    #[test]
    fn forecasts_ignore_hidden_reordering_and_masks_hide_our_moves() {
        let engine = Projection::new(crate::distill::TEACHER).unwrap();
        let source = crate::Teams::gen9ou_sets().unwrap();
        for me in SideId::BOTH {
            let check = |swap: Option<SideId>| {
                let mut teams = [source.generate(100).unwrap(),source.generate(101).unwrap()];
                if let Some(s) = swap {
                    for mon in &mut teams[s.index()].sets { mon.moves.swap(0,1); }
                }
                let mut battle = Battle::new(Format::gen9_ou(),teams,BattleOptions::new(Seed::fast(42))).unwrap();
                for side in SideId::BOTH {
                    battle.submit(side,Choice::team(&[0,1,2,3,4,5])).unwrap();
                }
                let mut tracker = PublicTracker::for_format(battle.format());
                for event in battle.drain_events() { tracker.apply(&event); }
                let own = OwnOverlay::from_request(&battle.request_data(me));
                let shown = pikapro::legal::shown_actions(&battle,me,&own.revealed());
                let v = PlayerView::new(me,&tracker,&own);
                let forecast = predict(&engine,&v,&shown,100).unwrap();
                for j in [3,FULL] {
                    let sum = forecast.rows.iter().map(|row| row[j]).sum::<f64>();
                    assert!((1.-sum).abs()<1e-10);
                }
                let mut rng = BattleRng::new(Seed::fast(42));
                let root = engine.sample(&v,&shown,&mut rng,&mut [0;6],0).unwrap();
                for (action,choice) in root.root_get_all_options().0.iter().filter_map(|&a| crate::map(a,&shown).map(|c| (a,c))) {
                    let label = recorded(&v,choice).unwrap();
                    assert_eq!(Some(label),projected(&root.side_one,action));
                }
                let hidden = masked(&engine,&v,&root,&mut rng).unwrap();
                (hidden.serialize(),root.serialize(),forecast.actions,forecast.rows)
            };
            let baseline = check(None);
            assert_eq!(baseline,check(Some(me.foe())));
            let altered = check(Some(me));
            assert_ne!(baseline.1,altered.1);
            assert_eq!(baseline.0,altered.0);
        }
    }
}
