//! Joint root actions over independent opponent hypotheses.
use super::{HashMap, MctsSideResult, MoveChoice, MoveNode, Node, Rng, SeedableRng, State, StdRng,
    evaluate, mcts_iteration, rng};
use std::time::{Duration, Instant};

const BONUS: f32 = 8.;

pub struct Results {
    pub actions: Vec<MctsSideResult>,
    pub visits: Vec<u32>,
    pub interrupted: bool,
}

fn nodes(actions: &[MoveChoice]) -> Vec<MoveNode> {
    actions.iter().map(|&move_choice| MoveNode { move_choice, total_score: 0., visits: 0 }).collect()
}

struct Tree {
    value: f32,
    replies: Vec<MoveNode>,
    children: HashMap<(usize,usize,usize),Box<[Node]>>,
}

fn run(worlds: &mut [(State,Vec<MoveChoice>)], actions: &[MoveChoice], prior: Option<usize>,
       batches: u32, time: Duration, rng: &mut impl Rng, stop: Option<&dyn Fn()->bool>) -> Results {
    let mut root = Node::new();
    root.root = true;
    let mut shared = nodes(actions);
    if let Some(i) = prior { shared[i].total_score = BONUS; }
    root.s1_options = Some(shared);
    let mut trees: Vec<_> = worlds.iter().map(|(state,replies)| Tree {
        value:evaluate(state), replies:nodes(replies), children:HashMap::new(),
    }).collect();
    let mut batch = || {
        for step in 0..1000 {
            if step%100==0 && stop.is_some_and(|expired| expired()) { return false; }
            let i = if worlds.len()==1 { 0 } else { rng.random_range(0..worlds.len()) };
            let tree = &mut trees[i];
            root.s2_options = Some(std::mem::take(&mut tree.replies));
            mcts_iteration(&mut root,&mut worlds[i].0,&tree.value,&mut tree.children,rng,&evaluate);
            tree.replies = root.s2_options.take().unwrap();
        }
        true
    };
    let mut interrupted = false;
    let timed = if time.is_zero() { 0 } else { 2 };
    'stages: for stage in 0..timed+batches {
        let start = Instant::now();
        for _ in 0..100 {
            if !batch() {
                interrupted = true;
                break 'stages;
            }
            if stage>=timed || start.elapsed()>=time { break; }
        }
    }
    let mut shared = root.s1_options.take().unwrap();
    if let Some(i) = prior { shared[i].total_score -= BONUS; }
    let actions = shared.into_iter().map(|node| MctsSideResult {
        move_choice:node.move_choice, total_score:node.total_score, visits:node.visits,
    }).collect();
    let visits = trees.iter().map(|t| t.replies.iter().map(|n| n.visits).sum()).collect();
    Results { actions, visits, interrupted }
}

/// Sample one world independently per iteration. Keep a single root address and
/// a separate reply table and child arena for each world throughout the search.
/// Supply identical side-one menus, a common prior index and legal local replies.
/// Poll the optional stop signal every 100 iterations between complete updates.
pub fn search(worlds: &mut [(State,Vec<MoveChoice>)], actions: &[MoveChoice], prior: Option<usize>,
              batches: u32, time: Duration, seed: Option<u64>, stop: Option<&dyn Fn()->bool>) -> Option<Results> {
    if !(1..=5).contains(&worlds.len()) || !(1..=u8::MAX as usize).contains(&actions.len()) ||
        prior.is_some_and(|i| i>=actions.len()) || !(1..=30).contains(&batches) ||
        worlds.iter().any(|(_,r)| r.is_empty() || r.len()>u8::MAX as usize ||
            (actions.contains(&MoveChoice::None) && r.contains(&MoveChoice::None))) {
        return None;
    }
    Some(if let Some(seed) = seed {
        run(worlds,actions,prior,batches,time,&mut StdRng::seed_from_u64(seed),stop)
    } else {
        run(worlds,actions,prior,batches,time,&mut rng(),stop)
    })
}
