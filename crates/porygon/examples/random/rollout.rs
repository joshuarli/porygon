use super::{play::{self, Game}, prior::{Bank, Opening, Result, opening}};
use pikapro::{Battle, BattleRng, Choice, LegalActions, SideId, SlotAction, Team};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};
use porygon::{agent::Agent, contract::{Fnv1a, Stream, rng_for, stream_seed}, exchange::Exchange};
use std::sync::OnceLock;

const WORLDS: usize = 8;
pub(super) const MIN_GAIN: u8 = 4;

#[derive(Clone,Copy)]
pub(super) enum Experiment<'a> { Prior, Replies, Select(&'a super::select::Model) }

impl Experiment<'_> {
    pub(super) fn arms(self) -> &'static [&'static str] {
        match self {
            Self::Prior => &["coarse","exact"],
            Self::Replies => &["mirror","simple","mixture"],
            Self::Select(_) => &["mirror","simple","mixture","pooled","learned"],
        }
    }

    pub(super) fn scores(self) -> &'static [&'static str] {
        match self {
            Self::Select(_) => Self::Replies.arms(),
            _ => self.arms(),
        }
    }
}

struct First<'a> {
    policy: &'a Exchange,
    proposal: Choice,
    actual: OnceLock<Choice>,
}

impl Agent for First<'_> {
    fn name(&self) -> &str { "exchange48-opening" }

    fn decide(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let base = self.policy.decide(view, legal, rng)?;
        Some(if self.actual.set(base).is_ok() { self.proposal } else { base })
    }
}

#[derive(Default,Debug,PartialEq,Eq)]
pub(super) struct Cost {
    pub(super) games: usize,
    pub(super) turns: usize,
    pub(super) decisions: usize,
    pub(super) refused: usize,
}

impl Cost {
    pub(super) fn add(&mut self, game: &Game) {
        self.games += 1;
        self.turns += usize::from(game.result.turns);
        self.decisions += game.decisions;
        self.refused += game.refused;
    }
}

pub(super) fn points(game: &Game, me: SideId) -> u8 {
    match game.result.winner {
        None => 1,
        Some(winner) => u8::from(winner == me) * 2,
    }
}

pub(super) fn intervene(teams: &[Team;2], draw: u64, me: SideId, policy: &Exchange,
                        rival: &dyn Agent, proposal: Choice,
                        opener: Option<&dyn Agent>) -> Result<(Game, Choice)> {
    let first = First { policy, proposal, actual: OnceLock::new() };
    let agents = SideId::BOTH.map(|s| if s == me { &first as &dyn Agent } else { rival });
    let initial = opener.map(|foe| SideId::BOTH.map(|s| if s==me { policy as &dyn Agent } else { foe }));
    let game = play::verified_from(teams, draw, initial.unwrap_or(agents), agents)?;
    Ok((game, first.actual.into_inner().ok_or("missing opening action")?))
}

#[derive(Debug,PartialEq,Eq)]
pub(super) struct Plan {
    pub(super) menu: Vec<SlotAction>,
    pub(super) base: usize,
    pub(super) counts: [usize;2],
    pub(super) examined: [usize;2],
    pub(super) scores: Vec<Vec<u8>>,
    pub(super) selected: Vec<usize>,
    pub(super) cost: Cost,
    pub(super) digest: [u8;32],
}

pub(super) fn choose(scores: &[u8], base: usize, margin: u8) -> usize {
    let mut best = base;
    for (i,&points) in scores.iter().enumerate() {
        if points > scores[best] { best = i; }
    }
    if scores[best] >= scores[base] + margin { best } else { base }
}

fn shown(battle: &Battle, me: SideId) -> (OwnOverlay,LegalActions) {
    let overlay = OwnOverlay::from_request(&battle.request_data(me));
    let menu = pikapro::legal::shown_actions(battle, me, &overlay.revealed());
    (overlay, menu)
}

pub(super) struct Root {
    me: SideId,
    observed: Opening,
    tracker: PublicTracker,
    overlay: OwnOverlay,
    menu: LegalActions,
}

impl Root {
    pub(super) fn capture(battle: &Battle, me: SideId) -> Result<Self> {
        let observed = Opening::observe(battle,me)?;
        let mut tracker = PublicTracker::for_format(battle.format());
        for event in battle.events() { tracker.apply(event); }
        let (overlay,menu) = shown(battle,me);
        Ok(Self { me, observed, tracker, overlay, menu })
    }
}

pub(super) struct Planner<'a> {
    pub(super) experiment: Experiment<'a>,
    pub(super) bank: &'a Bank,
    pub(super) policy: &'a Exchange,
    pub(super) own: &'a Team,
}

impl Planner<'_> {
    pub(super) fn choose(&self, root: Root, mut rng: BattleRng) -> Result<Plan> {
        let Root { me, observed, tracker, overlay, menu } = root;
        let view = PlayerView::new(me,&tracker,&overlay);
        let incumbent = self.policy.decide(&view,&menu,&mut rng).ok_or("missing incumbent")?;
        let base = menu.slot(0).iter().position(|&a| Choice::single(a) == incumbent)
            .ok_or("incumbent outside menu")?;
        self.plan(me,&observed,menu.slot(0),base,&mut rng)
    }

    fn plan(&self, me: SideId, observed: &Opening, menu: &[SlotAction],
            base: usize, rng: &mut BattleRng) -> Result<Plan> {
        let pool = self.bank.condition(self.own, observed)?;
        let replies = !matches!(self.experiment,Experiment::Prior);
        let pools = [if replies { &pool.matched } else { &pool.number }, &pool.matched];
        let counts = self.experiment.scores().len();
        let mut plan = Plan {
            menu: menu.to_vec(), base, counts: [pool.number.len(),pool.matched.len()], examined: [0;2],
            scores: vec![Vec::new();counts], selected: vec![base;self.experiment.arms().len()], cost: Cost::default(), digest: [0;32],
        };
        if plan.counts.contains(&0) { return Ok(plan); }
        let mut worlds = Vec::with_capacity(2*WORLDS);
        for world in 0..WORLDS {
            let seed = u64::from(rng.next_u32()) << 32 | u64::from(rng.next_u32());
            for (arm,entries) in pools.into_iter().enumerate() {
                if replies && arm == 1 { continue; }
                let mut samples = rng_for(seed,Stream::Teams);
                let mut found = None;
                for _ in 0..64 {
                    plan.examined[arm] += 1;
                    let team = *samples.sample(entries);
                    let state = opening(self.own,team,me,stream_seed(seed,Stream::Battle))?;
                    let view = Opening::observe(&state,me)?;
                    let matches = if !replies && arm == 0 { observed.same_lead(&view) } else { observed == &view };
                    if matches && shown(&state,me).1.slot(0) == menu {
                        found = Some(team);
                        break;
                    }
                }
                let Some(foe) = found else { return Ok(plan) };
                worlds.push((world,arm,seed,foe));
                if replies {
                    plan.examined[1] = plan.examined[0];
                    worlds.push((world,1,seed,foe));
                }
            }
        }
        let mut id = Fnv1a::new();
        plan.scores = vec![vec![0;menu.len()];counts];
        for (world,arm,seed,foe) in worlds {
            let rival: &dyn Agent = if replies && arm == 1 { &super::simple::Simple } else { self.policy };
            let teams = SideId::BOTH.map(|s| if s == me { self.own.clone() } else { foe.clone() });
            for (i,&choice) in menu.iter().enumerate() {
                let (game,_) = intervene(&teams,seed,me,self.policy,rival,Choice::single(choice),None)?;
                let value = points(&game,me);
                plan.scores[arm][i] += value;
                if replies && arm == usize::from(world >= WORLDS/2) {
                    plan.scores[2][i] += value;
                }
                plan.cost.add(&game);
                id.write(&game.digest);
            }
        }
        plan.digest = id.digest();
        plan.selected = plan.scores.iter().map(|s| choose(s,base,MIN_GAIN)).collect();
        if let Experiment::Select(model) = self.experiment { model.extend(&mut plan); }
        Ok(plan)
    }
}

#[test]
fn conservative_ties_and_clear_gains() {
    assert_eq!(choose(&[12,12,8],1,MIN_GAIN),1);
    assert_eq!(choose(&[12,9,11],1,MIN_GAIN),1);
    assert_eq!(choose(&[12,8,12],1,MIN_GAIN),0);
}

#[test]
fn opening_search_is_blind_to_private_reordering_and_future_draws() {
    let source = super::generator().unwrap();
    let mut seen = std::collections::HashSet::new();
    let bank = Bank::build(&source,64,&mut seen).unwrap();
    let policy = super::trial::incumbent().unwrap();
    let own = super::generate(&source,540672000).unwrap();
    let foe = super::generate(&source,super::prior::BANK).unwrap();
    let mut altered = foe.clone();
    altered.sets.swap(2,3);
    altered.sets[0].moves.swap(0,1);
    let planner = Planner { experiment: Experiment::Prior, bank: &bank, policy: &policy, own: &own };
    for me in SideId::BOTH {
        let rng = rng_for(870,Stream::AgentP1);
        let root = |rival,seed| Root::capture(&opening(&own,rival,me,seed).unwrap(),me).unwrap();
        let a = planner.choose(root(&foe,17),rng.clone()).unwrap();
        let b = planner.choose(root(&altered,29),rng).unwrap();
        assert_eq!(a,b);
        assert_eq!(a.cost.games,2*WORLDS*a.menu.len());
        assert!(a.scores.iter().all(|s| s.iter().all(|&n| usize::from(n)<=2*WORLDS)));
    }
}

#[test]
fn response_models_share_worlds_and_mixture_uses_eight_replies() {
    let source = super::generator().unwrap();
    let bank = Bank::build(&source,1,&mut std::collections::HashSet::new()).unwrap();
    let policy = super::trial::incumbent().unwrap();
    let own = super::generate(&source,573440006).unwrap();
    let foe = super::generate(&source,super::prior::BANK).unwrap();
    let teams = [own,foe];
    let me = SideId::P1;
    let battle = opening(&teams[0],&teams[1],me,17).unwrap();
    let root = || Root::capture(&battle,me).unwrap();
    let mut rng = rng_for(24,Stream::AgentP1);
    let planner = Planner { experiment: Experiment::Replies, bank: &bank, policy: &policy, own: &teams[0] };
    let replies = planner.choose(root(),rng.clone()).unwrap();
    let prior = Planner { experiment: Experiment::Prior, ..planner }.choose(root(),rng.clone()).unwrap();
    assert_eq!(replies.scores[0],prior.scores[1]);
    assert_eq!(replies.cost.games,prior.cost.games);
    assert_eq!(replies.examined,[WORLDS;2]);
    let root = root();
    policy.decide(&PlayerView::new(me,&root.tracker,&root.overlay),&root.menu,&mut rng).unwrap();
    let mut expected = vec![0;replies.menu.len()];
    for world in 0..WORLDS {
        let seed = u64::from(rng.next_u32()) << 32 | u64::from(rng.next_u32());
        let rival: &dyn Agent = if world < 4 { &policy } else { &super::simple::Simple };
        for (i,&action) in replies.menu.iter().enumerate() {
            let (game,_) = intervene(&teams,seed,me,&policy,rival,Choice::single(action),None).unwrap();
            expected[i] += points(&game,me);
        }
    }
    assert_eq!(replies.scores[2],expected);
}
