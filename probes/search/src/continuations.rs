use super::*;
use arena::{arbiter::pair, belief::{Particle, Prior, Strategy}, tree::{Method, policy}};
use pikapro::{Battle, BattleOptions, Seed, SideId};
use pikapro_protocol::{Perspective, Renderer, parse_choice_for};
use pikapro_view::{OwnOverlay, PublicTracker};
use porygon::{Manifest, Outcome, Shard, contract::{Stream, match_id, rng_for, stream_seed},
    engine::MAX_REQUESTS, student::{Example, Student}, teams::OPPONENT_MASK};
use std::{fmt::Write, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn shortlist(scores: &[(Action, f64)], legal: &LegalActions) -> Option<LegalActions> {
    let best = scores.iter().max_by(|a,b| a.1.total_cmp(&b.1))?;
    let next = scores.iter().filter(|x| x.0 != best.0).max_by(|a,b| a.1.total_cmp(&b.1))?;
    if !close_alternative(best.1, next.1) { return None; }
    pair::candidates(legal, map(best.0, legal)?, map(next.0, legal)?)
}

fn finish(mut p: Particle, me: SideId, first: Choice, reply: Option<Choice>,
          mut rng: BattleRng, agent: &dyn Agent) -> Option<u8> {
    if !p.advance(me, Some(first), reply) { return None; }
    p.observe();
    for _ in 0..MAX_REQUESTS {
        if let Some(result) = p.battle.result() {
            return Some(result.winner.map_or(1, |w| if w == me { 2 } else { 0 }));
        }
        let a = policy(&p, me, &mut rng, agent);
        let b = policy(&p, me.foe(), &mut rng, agent);
        if !p.advance(me, a, b) { return None; }
        p.observe();
    }
    None
}

pub(super) fn trials(particles: &[Particle], me: SideId, mask: &LegalActions, mut rng: BattleRng,
          responder: &dyn Agent, continuation: &dyn Agent) -> Option<String> {
    let mut results = String::new();
    for _ in 0..8 {
        let parent = rng.sample(particles);
        let mut branch = rng.clone();
        let first = parent.fork(&mut rng);
        let second = parent.fork(&mut branch);
        let reply = policy(&first, me.foe(), &mut rng, responder);
        for (p, &action) in [first, second].into_iter().zip(mask.slot(0)) {
            let score = finish(p, me, Choice::single(action), reply, rng.clone(), continuation)?;
            results.push(char::from(b'0' + score));
        }
    }
    Some(results)
}

fn target(scores: &str, n: usize) -> Result<Vec<f64>> {
    if scores.len() != 16 || !scores.bytes().all(|x| matches!(x,b'0'..=b'2')) {
        return Err("expected eight paired terminal scores".into());
    }
    let delta = scores.as_bytes().as_chunks::<2>().0.iter().take(n)
        .map(|p| f64::from(p[0]) - f64::from(p[1])).sum::<f64>();
    let first = 0.5 + delta / (4. * n as f64);
    Ok(vec![first, 1.-first])
}

#[derive(Clone, Copy)]
enum Comparison {
    Transfer,
    Stability,
}

impl Comparison {
    fn columns(self) -> &'static [&'static str] {
        match self {
            Self::Transfer => &["visits"],
            Self::Stability => &["visits", "visits_repeat"],
        }
    }
}

const REPEATS: &str = "root\tseed\tside\tturn\tparticles\tleader\trunner_up\tstudent32\tvisits\tvisits_repeat";

enum SearchTraining {
    Redraw(String),
    Score { judge: Box<Student>, out: String },
    Relabel(String),
    Value,
    Policy,
}

fn reversal(a: &str, b: &str) -> Result<bool> {
    Ok((target(a, 8)?[0] - 0.5) * (target(b, 8)?[0] - 0.5) < 0.)
}

fn search_target(a: &str, b: &str, mass: f64, value: bool) -> Result<Vec<f64>> {
    if !(0.0..=1.0).contains(&mass) { return Err("invalid visit probability".into()); }
    let mean = (target(a, 8)?[0] + target(b, 8)?[0]) / 2.;
    let p = if value { mean } else { mass };
    Ok(vec![p, 1.-p])
}

struct Study {
    training: Option<SearchTraining>,
    comparison: Option<(Comparison, String)>,
    visits: Projection,
    prior: Prior,
    agent: Student,
    rows: HashMap<String, String>,
    repeats: usize,
    examples: Vec<Example>,
    opportunities: usize,
    supported: usize,
    close: usize,
}

pub(super) fn matchup(source: &Teams, seed: u64) -> Result<[pikapro::Team; 2]> {
    Ok([source.generate(stream_seed(seed, Stream::Teams))?,
        source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?])
}

pub(super) fn replay(teams: [pikapro::Team; 2], tape: &Shard, me: SideId,
    mut observe: impl FnMut(u32, &PlayerView<'_>, &LegalActions, Vec<String>, Option<Choice>) -> Result<()>) -> Result<()> {
    let seed = tape.match_seed;
    let mut battle = Battle::new(Format::gen9_ou(), teams, BattleOptions::new(Seed::fast(stream_seed(seed, Stream::Battle))))?;
    let renderer = Renderer::new(battle.format(), Perspective::Player(me));
    let mut tracker = PublicTracker::for_format(battle.format());
    let mut decisions = tape.decisions.iter();
    for request in 1..=MAX_REQUESTS {
        if battle.is_over() { break; }
        let lines = renderer.log(battle.events());
        for event in battle.drain_events() { tracker.apply(&event); }
        let own = OwnOverlay::from_request(&battle.request_data(me));
        let view = PlayerView::new(me, &tracker, &own);
        let shown = pikapro::legal::shown_actions(&battle, me, &own.revealed());
        let pending = SideId::BOTH.map(|s| battle.request(s) != Request::Wait);
        let mut joint = [None; 2];
        for side in SideId::BOTH.into_iter().filter(|s| pending[s.index()]) {
            let d = decisions.next().ok_or("short tape")?;
            if (request, side) != (d.request, d.side) { return Err("decision drift".into()); }
            joint[side.index()] = Some(parse_choice_for(&battle, side, &d.choice, &[]).map_err(|e| format!("{e:?}"))?);
        }
        observe(request, &view, &shown, lines, joint[me.index()])?;
        for (side, choice) in SideId::BOTH.into_iter().zip(joint) {
            if let Some(c) = choice { battle.submit(side, c).map_err(|e| format!("{e:?}"))?; }
        }
    }
    let result = battle.result().ok_or("unfinished game")?;
    let outcome = match result.winner { None => Outcome::Draw, Some(SideId::P1) => Outcome::P1, Some(SideId::P2) => Outcome::P2 };
    if outcome != tape.outcome || result.turns != tape.turns || decisions.next().is_some() { return Err("replay drift".into()); }
    Ok(())
}

impl Study {
    fn game(&mut self, source: &Teams, tape: &Shard, me: SideId) -> Result<()> {
        let seed = tape.match_seed;
        let teams = matchup(source, seed)?;
        let mut strategy = Strategy::new(teams[me.index()].clone(), &self.prior, Method::Reuse);
        let stream = if me == SideId::P1 { Stream::AgentP1 } else { Stream::AgentP2 };
        let mut rng = rng_for(seed, stream);
        let mut redraws = matches!(self.training, Some(SearchTraining::Redraw(_))).then(|| {
            [1_u64, 2].map(|k| (
                Strategy::new(teams[me.index()].clone(), &self.prior, Method::Reuse),
                rng_for(seed ^ (k << 60), stream),
            ))
        });
        replay(teams, tape, me, |request, view, shown, lines, played| {
            if let Some(filters) = &mut redraws {
                for (filter, random) in filters {
                    filter.condition(view, lines.clone(), shown, random);
                }
            }
            strategy.condition(view, lines, shown, &mut rng);
            if let Some(played) = played {
                let fresh = redraws.as_mut().map(|filters| filters.each_mut().map(|(filter, _)|
                    filter.record(played).expect("condition created the frame")));
                let particles = strategy.record(played).ok_or("missing frame")?;
                if matches!(shown.request(), Request::Move) && shown.slot(0).len() >= 2 {
                    self.opportunities += 1;
                    if !particles.is_empty() {
                        self.supported += 1;
                        let key = format!("{}:{request}", tape.match_id);
                        let mut draw = BattleRng::new(Seed::fast(u64::from(rng.next_u32()) << 32 | u64::from(rng.next_u32())));
                        let chance = BattleRng::new(Seed::fast(u64::from(rng.next_u32()) << 32 | u64::from(rng.next_u32())));
                        let at = |i: usize| shown.slot(0).get(i).copied().map(Choice::single).ok_or("bad action index");
                        if let Some(training) = &mut self.training {
                            if let Some(row) = self.rows.remove(&key) {
                                let fields: Vec<_> = row.split('\t').collect();
                                let [s,side,turn,n,i,j,student,a,rest @ ..] = fields.as_slice() else {
                                    return Err("short comparison row".into());
                                };
                                let first = at(i.parse()?)?;
                                let second = at(j.parse()?)?;
                                let mask = pair::candidates(shown, first, second).ok_or("invalid pair")?;
                                if s.parse::<u64>()? != seed || *side != format!("{me:?}") || turn.parse::<u16>()? != view.turn()
                                    || n.parse::<usize>()? != particles.len()
                                    || trials(particles, me, &mask, chance, &self.agent, &self.agent).as_deref() != Some(*student)
                                { return Err(format!("stability drift {key}").into()); }
                                let example = Example::new(view, &mask, first).ok_or("unencodable pair")?;
                                match (training, rest) {
                                    (SearchTraining::Redraw(out), [b]) => {
                                        if reversal(a, b)? {
                                            write!(out, "{key}\t{seed}\t{a}\t{b}")?;
                                            for (index, pool) in fresh.ok_or("missing redraws")?.into_iter().enumerate() {
                                                let chance = rng_for(seed ^ (((index + 3) as u64) << 60)
                                                    ^ (u64::from(request) << 32), stream);
                                                let scores = if pool.is_empty() { String::from("unsupported") } else {
                                                    trials(pool, me, &mask, chance, &self.agent, &self.visits)
                                                        .ok_or("incomplete redraw")?
                                                };
                                                write!(out, "\t{}\t{scores}", pool.len())?;
                                            }
                                            out.push('\n');
                                        }
                                    }
                                    (SearchTraining::Score { judge, out }, []) => {
                                        let advantage = 2. * target(a, 8)?[0] - 1.;
                                        let choice = judge.decide(view, &mask, &mut draw).ok_or("no prediction")?;
                                        if !mask.is_legal(&choice) { return Err("invalid prediction".into()); }
                                        writeln!(out, "{key}\t{seed}\t{advantage}\t{}", u8::from(choice == second))?;
                                    }
                                    (SearchTraining::Relabel(out), [b]) => {
                                        let scores = self.visits.rank(view, shown, &mut draw).ok_or("unsupported root")?;
                                        let mass = |choice| scores.iter().filter(|x| map(x.0, shown) == Some(choice))
                                            .map(|x| x.1).sum::<f64>();
                                        let left = mass(first);
                                        let p = left / (left + mass(second));
                                        search_target(a, b, p, false)?;
                                        writeln!(out, "{key}\t{row}\t{p}")?;
                                    }
                                    (mode @ (SearchTraining::Value | SearchTraining::Policy), [b, p]) => {
                                        let y = search_target(a, b, p.parse()?, matches!(mode, SearchTraining::Value))?;
                                        self.examples.push(example.with_distribution(y)?);
                                    }
                                    _ => return Err("wrong comparison column count".into()),
                                }
                            }
                        } else if self.repeats == 0 {
                            if let Some(scores) = self.visits.rank(view, shown, &mut draw)
                                && let Some(mask) = shortlist(&scores, shown)
                            {
                                self.close += 1;
                                let index = |s| shown.slot(0).iter().position(|x| x == s).unwrap();
                                let student = trials(particles, me, &mask, chance.clone(), &self.agent, &self.agent);
                                if let Some((comparison, ledger)) = &mut self.comparison {
                                    let student = student.ok_or("incomplete Student32 trials")?;
                                    write!(ledger, "{key}\t{seed}\t{me:?}\t{}\t{}\t{}\t{}\t{student}",
                                        view.turn(), particles.len(), index(&mask.slot(0)[0]), index(&mask.slot(0)[1]))?;
                                    for _ in comparison.columns() {
                                        let visits = trials(particles, me, &mask, chance.clone(), &self.agent, &self.visits)
                                            .ok_or("incomplete Visits trials")?;
                                        write!(ledger, "\t{visits}")?;
                                    }
                                    ledger.push('\n');
                                } else if let Some(scores) = student {
                                    println!("{key} {} {} {scores}", index(&mask.slot(0)[0]), index(&mask.slot(0)[1]));
                                }
                            }
                        } else if let Some(row) = self.rows.remove(&key) {
                            let fields: Vec<_> = row.split_whitespace().collect();
                            let [a,b,scores] = fields.as_slice() else { return Err("bad row".into()); };
                            let first = at(a.parse()?)?;
                            let mask = pair::candidates(shown, first, at(b.parse()?)?).ok_or("invalid pair")?;
                            if trials(particles, me, &mask, chance, &self.agent, &self.agent).as_deref() != Some(*scores) {
                                return Err(format!("counterfactual drift {key}").into());
                            }
                            let example = Example::new(view, &mask, first).ok_or("unencodable pair")?;
                            self.examples.push(example.with_distribution(target(scores, self.repeats)?)?);
                        }
                    }
                }
            }
            Ok(())
        })
    }
}

pub fn run(args: Vec<String>) -> Result<()> {
    let mut training = None;
    let comparison = match args.first().map(String::as_str) {
        Some("stability") => Some(Comparison::Stability),
        Some("transfer") => Some(Comparison::Transfer),
        _ => None,
    };
    let (repeats, text, dirs) = match args.as_slice() {
        [cmd, path, dirs @ ..] if cmd == "redraw" => {
            training = Some(SearchTraining::Redraw(String::from(
                "root\tseed\tvisits\tvisits_repeat\tparticles_a\tdraw_a\tparticles_b\tdraw_b\n")));
            (0, fs::read_to_string(path)?, dirs)
        }
        [cmd, model, path, dirs @ ..] if cmd == "score-search" => {
            training = Some(SearchTraining::Score {
                judge: Box::new(Student::decode(&fs::read_to_string(model)?)?),
                out: String::from("root\tseed\tleader_advantage\toverride\n"),
            });
            (0, fs::read_to_string(path)?, dirs)
        }
        [cmd, path, dirs @ ..] if cmd == "relabel" => {
            training = Some(SearchTraining::Relabel(format!("{REPEATS}\tprobability\n")));
            (0, fs::read_to_string(path)?, dirs)
        }
        [cmd, mode, path, dirs @ ..] if cmd == "fit-search" => {
            training = Some(match mode.as_str() {
                "value" => SearchTraining::Value,
                "policy" => SearchTraining::Policy,
                _ => return Err("expected value or policy".into()),
            });
            (0, fs::read_to_string(path)?, dirs)
        }
        [cmd, dirs @ ..] if cmd == "collect" || comparison.is_some() => (0, String::new(), dirs),
        [cmd, mode, path, dirs @ ..] if cmd == "fit-pairs" => (
            match mode.as_str() { "one" => 1, "eight" => 8, _ => return Err("expected one or eight".into()) },
            fs::read_to_string(path)?, dirs),
        _ => return Err("see --help".into()),
    };
    if dirs.is_empty() { return Err("missing training directories".into()); }
    let mut rows = HashMap::new();
    let mut input = text.lines();
    if let Some(mode) = &training {
        let header = input.next().ok_or("missing stability header")?;
        let valid = match mode {
            SearchTraining::Score { .. } => header == REPEATS.trim_end_matches("\tvisits_repeat"),
            SearchTraining::Redraw(_) | SearchTraining::Relabel(_) => header == REPEATS,
            _ => header == format!("{REPEATS}\tprobability"),
        };
        if !valid || input.clone().next().is_none() { return Err("invalid stability ledger".into()); }
    }
    for line in input {
        let (key, data) = line.split_once(if training.is_some() { '\t' } else { ' ' }).ok_or("missing paired data")?;
        if rows.insert(key.to_owned(), data.to_owned()).is_some() { return Err("duplicate row".into()); }
    }
    let source = Teams::gen9ou_sets()?;
    let mut study = Study { visits: Projection::new(Policy::Visits)?, prior: Prior::generate(&source)?,
        agent: Student::decode(include_str!("../../../crates/porygon/tests/fixtures/student32.txt"))?,
        comparison: comparison.map(|mode| {
            let columns = mode.columns().join("\t");
            (mode, format!("root\tseed\tside\tturn\tparticles\tleader\trunner_up\tstudent32\t{columns}\n"))
        }),
        training, repeats, rows, examples: Vec::new(), opportunities: 0, supported: 0, close: 0 };
    let mut digest = Fnv1a::new();
    digest.write(include_bytes!("continuations.rs"));
    digest.write(include_bytes!("../../../crates/porygon/examples/arena/belief.rs"));
    digest.write(include_bytes!("../../../crates/porygon/examples/arena/tree.rs"));
    digest.write(include_bytes!("../../../crates/porygon/examples/arena/pair.rs"));
    digest.write(study.visits.name().as_bytes());
    digest.write(study.agent.name().as_bytes());
    digest.write(&[repeats as u8]);
    match study.training {
        Some(SearchTraining::Value) => digest.write(b"value"),
        Some(SearchTraining::Policy) => digest.write(b"policy"),
        _ => (),
    }
    digest.write(text.as_bytes());
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        let root = Path::new(dir);
        let receipt = fs::read_to_string(root.join("pairs.tsv"))?;
        let mut lines = receipt.lines();
        let header: Vec<_> = lines.next().ok_or("no header")?.split('\t').collect();
        let ["experimental-pairs-1", hash, policy, foe] = header.as_slice() else { return Err("bad header".into()); };
        let manifest = |label| Manifest::gen9ou("pikapro-teams:sets", label);
        let opponent = if comparison.is_some() || study.training.is_some() { "fp-v7-" } else { "fp-v4-" };
        if !policy.starts_with("projection-Visits-") || !foe.starts_with(opponent)
            || *hash != hex(&manifest(format!("{policy}/{foe}")).hash())
            || lines.next() != Some("seed\tA_as_p1\tA_as_p2") || lines.clone().next().is_none()
        { return Err(format!("expected Visits vs {opponent} development tapes").into()); }
        for line in lines {
            let mut fields = line.split('\t');
            let seed = fields.next().ok_or("missing seed")?.parse()?;
            for me in SideId::BOTH {
                let id = match_id(&manifest(format!("{policy}/{foe}/{me:?}")), seed, false);
                let tape = Shard::read(&root.join(format!("{id}.shard")))?;
                if !seen.insert((seed,me.index())) || tape.match_id != id || tape.match_seed != seed
                    || tape.swapped || fields.next() != Some(tape.outcome.as_str()) {
                    return Err("duplicate or mismatched tape".into());
                }
                digest.write(&tape.encode());
                study.game(&source, &tape, me)?;
            }
            if fields.next().is_some() { return Err("extra result".into()); }
        }
    }
    eprintln!("games={} opportunities={} supported={} close={} fit={}", seen.len(), study.opportunities,
        study.supported, study.close, study.examples.len());
    if !study.rows.is_empty() { return Err("unmatched rows".into()); }
    if let Some((_, ledger)) = study.comparison { print!("{ledger}"); }
    match study.training {
        Some(SearchTraining::Redraw(out) | SearchTraining::Relabel(out) | SearchTraining::Score { out, .. }) => print!("{out}"),
        None if repeats == 0 => (),
        _ => print!("{}", Student::fit(&mut study.examples, true, digest.digest())?),
    }
    Ok(())
}

#[test]
fn redraw_requires_opposite_strict_preferences() {
    let win = "2020202020202020";
    let loss = "0202020202020202";
    let tie = "2020202002020202";
    assert!(reversal(win, loss).unwrap());
    assert!(reversal(loss, win).unwrap());
    assert!(!reversal(win, win).unwrap());
    assert!(!reversal(tie, loss).unwrap());
    assert!(!reversal(win, tie).unwrap());
    assert!(reversal(tie, "20").is_err());
}

#[test]
fn search_labels_distinguish_pooled_visits_from_repeated_advantages() {
    let win = "2020202020202020";
    let loss = "0202020202020202";
    let tie = "2222222222222222";
    assert_eq!(search_target(win, loss, 0.6, true).unwrap(), [0.5, 0.5]);
    assert_eq!(search_target(win, tie, 0.6, true).unwrap(), [0.75, 0.25]);
    assert_eq!(search_target(win, loss, 0.6, false).unwrap(), [0.6, 0.4]);
    assert!(search_target(win, loss, f64::NAN, true).is_err());
    assert!(search_target(win, "20", 0.6, false).is_err());
}

#[test]
fn terminal_preferences_keep_ties_and_perspective() {
    let scores = "2011021111111111";
    assert_eq!(target(scores, 1).unwrap(), [1.,0.]);
    assert_eq!(target(scores, 8).unwrap(), [0.5,0.5]);
    assert_eq!(target("0202020202020202", 8).unwrap(), [0.,1.]);
    assert!(target("20", 8).is_err());
    assert!(target("3211021111111111", 8).is_err());
}

#[test]
fn reranking_only_offers_the_visit_leader_and_close_runner_up() {
    let mut slots = std::array::from_fn(|_| pikapro::legal::SlotActions::default());
    for i in 1..=3 { slots[0].push(SlotAction::Switch(i)); }
    let shown = LegalActions::from_slots(Request::Move, slots, 1, 6, 3);
    let mut scores = [(Action::Switch(PARTY[1]), 0.8), (Action::Switch(PARTY[2]), 0.8),
        (Action::Switch(PARTY[3]), 1.)];
    let mask = shortlist(&scores, &shown).unwrap();
    assert_eq!(mask.slot(0), &[SlotAction::Switch(3), SlotAction::Switch(2)]);
    scores[2].1 = 1.01;
    assert!(shortlist(&scores, &shown).is_none());
    scores[2].1 = 0.8;
    assert_eq!(shortlist(&scores, &shown).unwrap().slot(0), mask.slot(0));
}

#[test]
fn reversing_candidates_swaps_every_paired_outcome_without_mutating_the_root() {
    struct Abstain;
    impl Agent for Abstain {
        fn name(&self) -> &str { "abstain" }
        fn decide(&self, _: &PlayerView<'_>, _: &LegalActions, _: &mut BattleRng) -> Option<Choice> {
            None
        }
    }
    let source = Teams::gen9ou_sets().unwrap();
    let teams = [100,101].map(|seed| source.generate(seed).unwrap());
    let mut battle = Battle::new(Format::gen9_ou(), teams, BattleOptions::new(Seed::fast(7))).unwrap();
    for side in SideId::BOTH { battle.submit(side, Choice::team(&[0,1,2,3,4,5])).unwrap(); }
    let public = PublicTracker::for_format(battle.format());
    let mut root = Particle { battle, public };
    root.observe();
    let before = *root.battle.state();
    let student = Student::decode(include_str!("../../../crates/porygon/tests/fixtures/student32.txt")).unwrap();
    for me in SideId::BOTH {
        let legal = root.battle.legal_actions(me);
        let run = |a,b, continuation: &dyn Agent| {
            let mask = pair::candidates(legal, Choice::single(legal.slot(0)[a]), Choice::single(legal.slot(0)[b])).unwrap();
            trials(std::slice::from_ref(&root), me, &mask, BattleRng::new(Seed::fast(123)), &student, continuation)
        };
        assert!(run(0,1,&Abstain).is_none());
        let forward = run(0,1,&student).unwrap();
        let reverse = run(1,0,&student).unwrap();
        for (i, score) in forward.bytes().enumerate() { assert_eq!(score, reverse.as_bytes()[i ^ 1]); }
        assert_eq!(*root.battle.state(), before);
    }
}
