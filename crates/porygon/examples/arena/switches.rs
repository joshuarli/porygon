use super::{alternatives, fast_team, lead::Lead, lower_at, openings::{self, Draw}, simple::Simple};
use pikapro::{BattleRng, Choice, LegalActions, Request, SideId, SlotAction, legal::SlotActions};
use pikapro_protocol::format_choice;
use pikapro_view::PlayerView;
use porygon::{Manifest, Runner, Search, Shard, Teams, agent::Agent, agents::Heuristic, contract::Fnv1a,
    engine::RecordedBattle, exchange::Exchange, play_verified, shard::hex, student::{Example, Student}};
use std::{fs, io::{BufWriter, Write}, path::Path, sync::{OnceLock, atomic::{AtomicUsize, Ordering}}};

type Result<T> = std::result::Result<T, String>;
const TRAIN: u64 = 478412800;
const TEST: u64 = 481689600;
const POOLS: [&str; 3] = ["sets", "uniform", "hybrid"];

fn moves(legal: &LegalActions) -> Option<LegalActions> {
    if legal.request() != Request::Move { return None; }
    let mut slots = std::array::from_fn(|_| SlotActions::default());
    for &action in legal.slot(0) {
        if matches!(action, SlotAction::Move { .. }) { slots[0].push(action); }
    }
    if slots[0].is_empty() { return None; }
    Some(LegalActions::from_slots(Request::Move, slots, 1, legal.team_len() as u8, 0))
}

#[derive(Clone, Copy)]
enum Arm<'a> { Switch, Stay, Learned(&'a Student) }

#[derive(PartialEq, Debug)]
struct Root {
    ordinal: usize,
    turn: u16,
    menu: Vec<SlotAction>,
    proposals: [Choice; 2],
}

struct Selection {
    root: Root,
    stay: bool,
    sample: Option<Example>,
}

struct First<'a> {
    policy: &'a Lead,
    arm: Arm<'a>,
    requests: AtomicUsize,
    selected: OnceLock<Selection>,
}

impl Agent for First<'_> {
    fn name(&self) -> &str {
        match self.arm {
            Arm::Switch => "switch",
            Arm::Stay => "stay",
            Arm::Learned(model) => model.name(),
        }
    }

    fn decide(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        if self.selected.get().is_some() { return self.policy.decide(view, legal, rng); }
        if !view.own.updated { self.requests.fetch_add(1, Ordering::Relaxed); }
        let mut fork = rng.clone();
        let base = self.policy.decide(view, legal, rng)?;
        if !matches!(base, Choice::Actions([SlotAction::Switch(_), _])) { return Some(base); }
        let Some(restricted) = moves(legal) else { return Some(base); };
        let other = self.policy.decide(view, &restricted, &mut fork)?;
        let pair = alternatives::candidates(legal, base, other)?;
        let (chosen, sample) = match self.arm {
            Arm::Switch => (base, Some(Example::new(view, &pair, base)?)),
            Arm::Stay => (other, None),
            Arm::Learned(model) => (model.decide(view, &pair, &mut fork)?, None),
        };
        let root = Root {
            ordinal: self.requests.load(Ordering::Relaxed).checked_sub(1)?,
            turn: view.public.turn,
            menu: legal.slot(0).to_vec(),
            proposals: [base, other],
        };
        self.selected.set(Selection { root, stay: chosen == other, sample }).ok()?;
        Some(chosen)
    }
}

struct Observation {
    points: [u8; 3],
    event: &'static str,
    turn: u16,
    stayed: bool,
    sample: Option<Example>,
}

fn accepted(left: &RecordedBattle, right: &RecordedBattle, seat: SideId, root: &Root) -> Result<bool> {
    let pos = |game: &RecordedBattle| game.decisions.iter().enumerate().filter(|(_,d)| d.side == seat)
        .nth(root.ordinal).map(|(index,_)| index).ok_or("missing switch decision");
    let index = pos(left)?;
    if index != pos(right)? || left.decisions[..index] != right.decisions[..index] ||
        left.decisions[index].request != right.decisions[index].request {
        return Err("intervention prefix changed".into());
    }
    let executed = [left, right].into_iter().zip(root.proposals)
        .all(|(game, proposal)| game.decisions[index].choice == format_choice(&proposal, 1));
    if !executed && left != right { return Err("refusal changed the continuation".into()); }
    Ok(executed)
}

fn trial(draw: &Draw, seat: SideId, policy: &Lead, rival: &dyn Agent,
         model: Option<&Student>, digest: &mut Fnv1a) -> Result<Observation> {
    let mut play = |arm| {
        let target = First { policy, arm, requests: AtomicUsize::new(0), selected: OnceLock::new() };
        let mut players = [&target as &dyn Agent, rival];
        if seat == SideId::P2 { players.swap(0, 1); }
        let game = play_verified(&Runner::new(players), draw.teams.clone(), draw.seed)?;
        let label = format!("first-switch/{}/{}/{}/{seat:?}", policy.name(), target.name(), rival.name());
        let manifest = Manifest::gen9ou(draw.source, label);
        let tape = Shard::new(&manifest, draw.seed, false, game.outcome, game.turns, game.decisions.clone());
        digest.write(&tape.encode());
        Ok::<_, String>((game, target.selected.into_inner()))
    };
    let (left, first) = play(Arm::Switch)?;
    let (right, second) = play(Arm::Stay)?;
    let score = |g: &RecordedBattle| g.winner.map_or(1, |s| 2*u8::from(s == seat));
    let mut result = Observation { points: [score(&left),score(&right),0],
        event: "absent", turn: 0, stayed: false, sample: None };
    if let Some(student) = model {
        let (observed, selected) = play(Arm::Learned(student))?;
        if selected.as_ref().map(|s| &s.root) != first.as_ref().map(|s| &s.root) {
            return Err("learned policy intervened on a different request".into());
        }
        result.stayed = selected.is_some_and(|s| s.stay);
        if &observed != if result.stayed { &right } else { &left } {
            return Err("learned rollout differs from its selected branch".into());
        }
        result.points[2] = score(&observed);
    }
    match (first, second) {
        (None, None) if left == right => {}
        (Some(a), Some(b)) if a.root == b.root => {
            result.turn = a.root.turn;
            result.event = if accepted(&left, &right, seat, &a.root)? { "played" } else { "refused" };
            if model.is_none() && result.points[0] != result.points[1] {
                let p = 0.5 + (f64::from(result.points[0])-f64::from(result.points[1])) / 4.;
                result.sample = Some(a.sample.ok_or("missing switch sample")?.with_distribution(vec![p,1.-p])?);
            }
        }
        _ => return Err("unpaired voluntary switch".into()),
    }
    Ok(result)
}

struct Pair {
    seed: u64,
    fast: bool,
    peer: usize,
    seats: [Observation; 2],
    checksum: [u8; 32],
}

fn collect(draws: &[Draw], policy: &Lead, peers: &[&dyn Agent], model: Option<&Student>) -> Result<Vec<Pair>> {
    let observe = |draw: &Draw| {
        let fast = draw.teams.iter().any(fast_team);
        if fast && model.is_none() { return Ok(None); }
        let peer = (draw.seed / 2) as usize % peers.len();
        let mut digest = Fnv1a::new();
        let [one,two] = SideId::BOTH.map(|seat| trial(draw, seat, policy, peers[peer], model, &mut digest)
            .map_err(|e| format!("{} {seat:?}: {e}", draw.seed)));
        Ok::<_, String>(Some(Pair { seed: draw.seed, fast, peer, seats: [one?, two?], checksum: digest.digest() }))
    };
    std::thread::scope(|scope| {
        let jobs = draws.chunks(draws.len().div_ceil(4)).map(|chunk| scope.spawn(move || {
            chunk.iter().filter_map(|draw| observe(draw).transpose()).collect::<Result<Vec<_>>>()
        })).collect::<Vec<_>>();
        let mut pairs = Vec::new();
        for job in jobs { pairs.extend(job.join().map_err(|_| "switch worker failed")??); }
        Ok(pairs)
    })
}

fn write(out: &mut impl Write, label: &str, names: &[&str], pairs: &[Pair]) -> std::io::Result<[u8;32]> {
    let mut digest = Fnv1a::new();
    for pair in pairs {
        digest.write(&pair.checksum);
        write!(out, "{label}\t{}\t{}\t{}", pair.seed, names[pair.peer], u8::from(pair.fast))?;
        for seat in &pair.seats {
            let prediction = if label == "train" { "-".to_string() }
                else { format!("{}{}", u8::from(seat.stayed), seat.points[2]) };
            write!(out, "\t{}\t{}\t{}\t{}\t{prediction}",
                seat.turn, seat.event, seat.points[0], seat.points[1])?;
        }
        writeln!(out)?;
    }
    Ok(digest.digest())
}

#[derive(Default)]
struct Summary {
    points: [usize;3],
    hist: [[usize;9];2],
}

impl Summary {
    fn record(&mut self, pair: &Pair) {
        let [a,b] = &pair.seats;
        let points = std::array::from_fn::<_,3,_>(|i| usize::from(a.points[i]+b.points[i]));
        for (total, n) in self.points.iter_mut().zip(points) { *total += n; }
        for (i,hist) in self.hist.iter_mut().enumerate() { hist[4 + points[2] - points[i]] += 1; }
    }

    fn report(&self, out: &mut impl Write, group: &str) -> std::io::Result<bool> {
        let mut passed = true;
        for (i,base) in ["lead48","stay"].into_iter().enumerate() {
            let h = &self.hist[i];
            let n: usize = h.iter().sum();
            if n == 0 { return Err(std::io::Error::other("empty evaluation stratum")); }
            let rate = |arm: usize| self.points[arm] as f64 / (4*n) as f64;
            let lower = lower_at(h, 480.);
            passed &= lower > 0.;
            writeln!(out, "{group}\t{base}\t{n}\t{:.8}\t{:.8}\t{:.8}\t{lower:.8}\t{h:?}",
                rate(2), rate(i), rate(2)-rate(i))?;
        }
        Ok(passed)
    }
}

fn experiment(dir: &Path) -> std::result::Result<bool, Box<dyn std::error::Error>> {
    let sets = Teams::gen9ou_sets()?;
    let uniform = Teams::gen9ou_uniform()?;
    let mut seen = openings::exclusions(&sets, &uniform)?;
    let mut draw = |seed, label, n| openings::draw(&sets, &uniform, &mut seen, seed, label, n);
    draw(openings::TRAIN, "train", openings::PAIRS)?;
    for (i,pool) in POOLS.into_iter().enumerate() {
        draw(openings::TEST + 32768*i as u64, pool, openings::PAIRS)?;
    }
    let policy = Lead::decode(openings::LEAD)?;
    let exchange = Exchange::decode(include_str!("../../tests/fixtures/exchange48.txt"))?;
    let student = Student::decode(include_str!("../../tests/fixtures/student32.txt"))?;
    let peers: [&dyn Agent; 4] = [&Heuristic, &exchange, &student, &policy];
    let mut rows = BufWriter::new(fs::File::create_new(dir.join("pairs.tsv"))?);
    writeln!(rows, "pool\tseed\tpeer\tfast\tturn1\tevent1\tswitch1\tstay1\tmodel1\tturn2\tevent2\tswitch2\tstay2\tmodel2")?;
    let mut blocks = fs::File::create_new(dir.join("blocks.tsv"))?;
    writeln!(blocks, "pool\tpeer\tstart\tlast\tpairs\tgames\tchecksum")?;
    let mut scores = fs::File::create_new(dir.join("scores.tsv"))?;
    writeln!(scores, "group\tcontrol\tpairs\tmodel\tbase\tdelta\tlower\thistogram")?;
    let mut training = Vec::new();
    let mut corpus = Fnv1a::new();
    corpus.write(include_bytes!("switches.rs"));
    corpus.write(include_bytes!("pair.rs"));
    for i in 0..4 {
        let first = TRAIN + 32768*i;
        let draws = draw(first, "train", 16384)?;
        let pairs = collect(&draws, &policy, &peers, None)?;
        let digest = write(&mut rows, "train", &["heuristic","exchange48","student32","lead48"], &pairs)?;
        corpus.write(&digest);
        let n = pairs.len();
        writeln!(blocks, "train\tmixed\t{first}\t{}\t{n}\t{}\t{}", first+16383, n*4, hex(&digest))?;
        training.extend(pairs.into_iter().flat_map(|p| p.seats).filter_map(|s| s.sample));
        eprintln!("train {first} pairs={n} cumulative_labels={}", training.len());
    }
    let weights = Student::fit(&mut training, true, corpus.digest())?;
    drop(training);
    let model = Student::decode(&weights)?;
    fs::write(dir.join("switch.txt"), weights)?;
    let mut passed = true;
    let duel = Search::default();
    for (i,pool) in POOLS.into_iter().enumerate() {
        for (j,(name,rival)) in [("simple",&Simple as &dyn Agent), ("duel",&duel)].into_iter().enumerate() {
            let mut all = Summary::default();
            let mut fast = Summary::default();
            for block in 0..4 {
                let first = TEST + 32768 * ((i*2+j)*4+block) as u64;
                let draws = draw(first, pool, 12288)?;
                let pairs = collect(&draws, &policy, &[rival], Some(&model))?;
                let digest = write(&mut rows, pool, &[name], &pairs)?;
                let n = pairs.len();
                let last = pairs.last().ok_or("empty evaluation block")?.seed;
                writeln!(blocks, "{pool}\t{name}\t{first}\t{last}\t{n}\t{}\t{}", n*6, hex(&digest))?;
                for pair in pairs {
                    all.record(&pair);
                    if pair.fast { fast.record(&pair); }
                }
            }
            passed &= all.report(&mut scores, &format!("{pool}/{name}/all"))?;
            passed &= fast.report(&mut scores, &format!("{pool}/{name}/fast"))?;
            eprintln!("verified {pool}/{name}");
        }
    }
    rows.flush()?;
    eprintln!("distinct rosters including exclusions {}", seen.len());
    Ok(passed)
}

pub(super) fn run(dir: &Path) -> Result<()> {
    if openings::publish(dir, experiment)? { Ok(()) } else { Err("switch screen failed".into()) }
}

#[test]
fn voluntary_moves_keep_tera_and_exclude_forced_replacements() {
    let mut slots = std::array::from_fn(|_| SlotActions::default());
    for gimmick in [None, Some(pikapro::Gimmick::Terastallize)] {
        slots[0].push(SlotAction::Move { index: 2, target: None, gimmick });
    }
    slots[0].push(SlotAction::Switch(1));
    let legal = LegalActions::from_slots(Request::Move, slots, 1, 6, 1);
    let restricted = moves(&legal).unwrap();
    assert_eq!(restricted.slot(0), &legal.slot(0)[..2]);
    assert!(!restricted.is_legal(&Choice::single(SlotAction::Switch(1))));
    assert!(moves(&LegalActions::from_slots(Request::ForceSwitch { slots: [true,false] }, slots, 1, 6, 1)).is_none());
}

#[test]
fn first_switch_is_paired_and_the_selected_path_replays_exactly() {
    let source = Teams::gen9ou_sets().unwrap();
    let policy = Lead::decode(openings::LEAD).unwrap();
    let model = Student::decode(include_str!("../../tests/fixtures/student32.txt")).unwrap();
    let mut events = [0; 3];
    for seed in 206438400..206438464 {
        let draw = Draw { seed, source: "pikapro-teams:sets", teams: super::pair(&source, seed).unwrap() };
        for seat in SideId::BOTH {
            let train = trial(&draw, seat, &policy, &Simple, None, &mut Fnv1a::new()).unwrap();
            let test = trial(&draw, seat, &policy, &Simple, Some(&model), &mut Fnv1a::new()).unwrap();
            assert_eq!(train.event, test.event);
            assert_eq!(&train.points[..2], &test.points[..2]);
            assert_eq!(test.points[2], test.points[usize::from(test.stayed)]);
            assert_eq!(train.sample.is_some(), train.points[0] != train.points[1]);
            assert!(test.sample.is_none());
            events[0] += usize::from(test.event == "absent");
            events[1] += usize::from(test.event == "played");
            events[2] += usize::from(train.sample.is_some());
        }
    }
    assert!(events.into_iter().all(|n| n > 0), "{events:?}");
}

#[test]
fn a_refused_switch_does_not_become_a_training_label() {
    use porygon::{Outcome, contract::Decision};
    let proposals = [SlotAction::Switch(1),
        SlotAction::Move { index: 0, target: None, gimmick: None }].map(Choice::single);
    let root = Root { ordinal: 0, turn: 1, menu: Vec::new(), proposals };
    let tape = |choice| RecordedBattle {
        decisions: vec![
            Decision { request: 1, side: SideId::P1, choice: "move 1".into() },
            Decision { request: 1, side: SideId::P2, choice: format_choice(&choice,1) },
        ],
        winner: None, turns: 1, outcome: Outcome::Draw, reason: pikapro::EndReason::TurnLimit,
    };
    let [left,mut right] = proposals.map(tape);
    assert!(accepted(&left, &right, SideId::P2, &root).unwrap());
    assert!(!accepted(&right, &right, SideId::P2, &root).unwrap());
    assert!(accepted(&right, &left, SideId::P2, &root).is_err());
    right.decisions[0].choice = "move 2".into();
    assert!(accepted(&left, &right, SideId::P2, &root).is_err());
}

#[test]
fn bounds_are_clustered_by_draw_including_absent_switches() {
    let obs = |points| Observation { points, turn: 0, stayed: false, event: "absent", sample: None };
    let mut summary = Summary::default();
    let mut buf = Vec::new();
    assert!(summary.report(&mut buf,"none").is_err());
    let mut pair = Pair { seed: 1, fast: false, peer: 0,
        seats: [obs([0,2,2]),obs([1,0,1])], checksum: [0;32] };
    summary.record(&pair);
    pair.seats = [obs([2,2,2]),obs([1,1,1])];
    summary.record(&pair);
    assert_eq!(summary.points, [4,5,6]);
    assert_eq!(summary.hist[0], [0,0,0,0,1,0,1,0,0]);
    assert_eq!(summary.hist[1], [0,0,0,0,1,1,0,0,0]);
    assert!(!summary.report(&mut buf,"small").unwrap());
}
