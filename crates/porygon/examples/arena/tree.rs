use pikapro::{BattleRng, Choice, LegalActions, Request, SideId, state::SideCondition};
use pikapro_view::{OwnOverlay, PlayerView, StatusKind};
use porygon::{agent::Agent, agents::Heuristic};

use super::belief::Particle;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method<'a> { Guided, Rescue, Refresh, Reuse, Seeds, Strata, Hybrid(&'a porygon::student::Student), Opponent(&'a porygon::student::Student), Mixed, Uct, Learned(&'a super::value::Net), Epoch(Role) }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role { Order, Prior, Rollout, Opponent, Fallback, Combined }

pub static EPOCH: std::sync::LazyLock<porygon::policy::Policy> = std::sync::LazyLock::new(||
    super::linear(include_str!("../../tests/fixtures/epoch64.txt")).expect("frozen epoch 64"));

impl<'a> Method<'a> {
    pub fn fallback(self) -> &'a dyn Agent {
        if let Self::Hybrid(student) = self { return student; }
        if matches!(self, Self::Epoch(Role::Fallback | Role::Combined)) { &*EPOCH } else { &Heuristic }
    }

    fn continuation(self, ours: bool) -> &'static dyn Agent {
        match (self, ours) {
            (Self::Epoch(Role::Rollout | Role::Combined), true)
            | (Self::Epoch(Role::Opponent), false) => &*EPOCH,
            _ => &Heuristic,
        }
    }
}

pub(crate) fn policy(p: &Particle, side: SideId, rng: &mut BattleRng, agent: &dyn Agent) -> Option<Choice> {
    if p.battle.request(side) == Request::Wait { return None; }
    let mut overlay = OwnOverlay::from_request(&p.battle.request_data(side));
    loop {
        let shown = pikapro::legal::shown_actions(&p.battle, side, &overlay.revealed());
        let choice = agent.decide(&PlayerView::new(side, &p.public, &overlay), &shown, rng)?;
        if !shown.is_legal(&choice) { return None; }
        if p.battle.legal_actions(side).is_legal(&choice) { return Some(choice); }
        super::reveal_refusal(&p.battle, &mut overlay, choice).ok()?;
    }
}

fn value(p: &Particle, me: SideId) -> f64 {
    if let Some(result) = p.battle.result() {
        return result.winner.map_or(0.0, |w| if w == me { 1.0 } else { -1.0 });
    }
    let resources = |side| {
        let team = p.public.side(side);
        let mut total = if team.tera_used { 0.0 } else { 0.15 };
        for mon in &team.mons {
            if mon.is_fainted() { continue; }
            let hp = if mon.hp.max == 0 { 1.0 } else { mon.hp.hp as f64 / mon.hp.max as f64 };
            total += 0.3 + 0.7 * hp - if mon.status == StatusKind::None { 0.0 } else { 0.12 };
        }
        for hazard in [SideCondition::StealthRock, SideCondition::Spikes,
                       SideCondition::ToxicSpikes, SideCondition::StickyWeb] {
            total -= 0.08 * team.condition(hazard).layers as f64;
        }
        total
    };
    ((resources(me) - resources(me.foe())) / 3.0).tanh()
}

fn step(p: &mut Particle, me: SideId, a: Option<Choice>, b: Option<Choice>) -> Option<()> {
    if !p.advance(me, a, b) { return None; }
    p.observe();
    Some(())
}

fn rollout(mut p: Particle, me: SideId, rng: &mut BattleRng, depth: usize, method: Method<'_>) -> Option<f64> {
    for _ in depth..6 {
        if p.battle.is_over() { break; }
        let a = policy(&p, me, rng, method.continuation(true));
        let b = policy(&p, me.foe(), rng, method.continuation(false));
        step(&mut p, me, a, b)?;
    }
    if !p.battle.is_over() && let Method::Learned(net) = method {
        return Some(net.score(&p.public, me));
    }
    Some(value(&p, me))
}

fn responses(p: &Particle, side: SideId) -> Vec<Option<Choice>> {
    if p.battle.request(side) == Request::Wait { return vec![None]; }
    p.battle.legal_actions(side).joint().into_iter().map(Some).collect()
}

fn probabilities(regrets: &[f64]) -> Vec<f64> {
    let sum: f64 = regrets.iter().map(|r| r.max(0.0)).sum();
    regrets.iter().map(|r| if sum > 0.0 { r.max(0.0) / sum } else { 1.0 / regrets.len() as f64 }).collect()
}

fn mixed(matrix: &[Vec<f64>]) -> Vec<f64> {
    let mut row = vec![0.0; matrix.len()];
    let mut col = vec![0.0; matrix[0].len()];
    let mut strategy = vec![0.0; row.len()];
    for _ in 0..128 {
        let (x, y) = (probabilities(&row), probabilities(&col));
        let mut payoff = 0.0;
        for (i, values) in matrix.iter().enumerate() {
            strategy[i] += x[i] / 128.0;
            for (j, &v) in values.iter().enumerate() {
                row[i] += v * y[j];
                col[j] -= v * x[i];
                payoff += v * x[i] * y[j];
            }
        }
        for r in &mut row { *r -= payoff; }
        for c in &mut col { *c += payoff; }
    }
    strategy
}

#[derive(Default)]
struct Bandit {
    scores: Vec<(Option<Choice>, u32, f64)>,
    visits: u32,
}

impl Bandit {
    fn pick(&mut self, options: &[Option<Choice>]) -> usize {
        let mut best = (f64::NEG_INFINITY, 0);
        for &action in options {
            let Some(i) = self.scores.iter().position(|s| s.0 == action) else {
                self.scores.push((action, 0, 0.0));
                return self.scores.len() - 1;
            };
            let (_, n, total) = self.scores[i];
            let score = total / n as f64 + (0.5 * (self.visits as f64).ln() / n as f64).sqrt();
            if score > best.0 { best = (score, i); }
        }
        best.1
    }

    fn record(&mut self, index: usize, reward: f64) {
        self.visits += 1;
        self.scores[index].1 += 1;
        self.scores[index].2 += reward;
    }
}

#[derive(Default)]
struct Node {
    us: Bandit,
    them: Bandit,
    children: std::collections::BTreeMap<(usize, usize), Node>,
}

impl Node {
    fn visit(&mut self, mut p: Particle, me: SideId, rng: &mut BattleRng, depth: usize) -> Option<f64> {
        if p.battle.is_over() || depth == 6 { return Some(value(&p, me)); }
        let mut ours = responses(&p, me);
        let mut theirs = responses(&p, me.foe());
        rng.shuffle(&mut ours);
        rng.shuffle(&mut theirs);
        let i = self.us.pick(&ours);
        let j = self.them.pick(&theirs);
        step(&mut p, me, self.us.scores[i].0, self.them.scores[j].0)?;
        let score = match self.children.entry((i, j)) {
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert(Node::default());
                rollout(p, me, rng, depth + 1, Method::Uct)?
            }
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut().visit(p, me, rng, depth + 1)?,
        };
        self.us.record(i, score);
        self.them.record(j, -score);
        Some(score)
    }
}

pub fn select(particles: &[Particle], view: &PlayerView<'_>, shown: &LegalActions, baseline: Choice,
              method: Method<'_>, rng: &mut BattleRng, simulations: &mut usize) -> Option<Choice> {
    let me = view.me;
    let mut actions = shown.joint();
    if particles.is_empty() || actions.len() < 2 { return None; }
    let preferred = if matches!(method, Method::Epoch(Role::Order | Role::Prior)) {
        EPOCH.decide(view, shown, &mut rng.clone())
    } else { None };
    if method == Method::Epoch(Role::Order) && let Some(c) = preferred {
        actions.sort_by_key(|a| *a != c);
    }
    let mut total = vec![0.0; actions.len()];
    for p in particles {
        if actions.iter().any(|c| !p.battle.legal_actions(me).is_legal(c)) { return None; }
        let replies = responses(p, me.foe());
        let budget = actions.len() * replies.len();
        match method {
            Method::Uct => {
                let mut root = Node::default();
                for _ in 0..budget {
                    root.visit(p.fork(rng), me, rng, 0)?;
                    *simulations += 1;
                }
                for (i, a) in actions.iter().enumerate() {
                    let (_, visits, _) = root.us.scores.iter().find(|s| s.0 == Some(*a))?;
                    total[i] += f64::from(*visits) / budget as f64;
                }
            }
            Method::Mixed | Method::Guided | Method::Rescue | Method::Refresh | Method::Reuse | Method::Seeds | Method::Strata | Method::Hybrid(_) | Method::Opponent(_) | Method::Learned(_) | Method::Epoch(_) => {
                let mut matrix = vec![vec![0.0; replies.len()]; actions.len()];
                for j in 0..replies.len() {
                    let reply = if method == Method::Mixed { replies[j] } else {
                        let model = match method {
                            Method::Opponent(student) if j % 2 == 0 => student as &dyn Agent,
                            _ => method.continuation(false),
                        };
                        policy(p, me.foe(), rng, model)
                    };
                    let common = p.fork(rng);
                    for (i, &action) in actions.iter().enumerate() {
                        let mut child = Particle { battle: common.battle.clone(), public: common.public };
                        step(&mut child, me, Some(action), reply)?;
                        matrix[i][j] = rollout(child, me, rng, 1, method)?;
                        *simulations += 1;
                    }
                }
                let estimates = if method == Method::Mixed { mixed(&matrix) } else {
                    matrix.iter().map(|row| row.iter().sum::<f64>() / row.len() as f64).collect()
                };
                for (score, delta) in total.iter_mut().zip(estimates) { *score += delta; }
            }
        }
    }
    if method == Method::Mixed {
        let mut draw = rng.next_u32() as f64 / 4294967296.0 * particles.len() as f64;
        for (&choice, mass) in actions.iter().zip(total) {
            draw -= mass;
            if draw < 0.0 { return Some(choice); }
        }
        return actions.last().copied();
    }
    if method == Method::Epoch(Role::Prior)
        && let Some(i) = actions.iter().position(|c| Some(*c) == preferred) {
        total[i] += 0.05 * particles.len() as f64;
    }
    let mut best = if method == Method::Epoch(Role::Order) { 0 } else {
        actions.iter().position(|c| *c == baseline)?
    };
    for (i, &score) in total.iter().enumerate() {
        if score > total[best] { best = i; }
    }
    Some(actions[best])
}

#[test]
fn regret_matching_handles_dominance_and_matching_pennies() {
    assert!(mixed(&[vec![1.0, 0.5], vec![0.0, -1.0]])[0] > 0.98);
    assert_eq!(mixed(&[vec![1.0, -1.0], vec![-1.0, 1.0]]), [0.5, 0.5]);
}
