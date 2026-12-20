use std::sync::OnceLock;
mod pair;

use pikapro::{BattleRng, Choice, LegalActions, Request, SideId};
use pikapro_view::PlayerView;
use porygon::agent::Agent;
use porygon::agents::Heuristic;
use porygon::contract::{Fnv1a, Stream};
use porygon::exchange::Exchange;
use porygon::student::{Example, Student};
use porygon::teams::OPPONENT_MASK;
use porygon::{Manifest, Runner, Teams};

struct Intervention<'a> {
    base: &'a Student,
    alternative: &'a Exchange,
    selected: OnceLock<(Choice, Example)>,
    intervene: bool,
    paired: bool,
}

impl Agent for Intervention<'_> {
    fn name(&self) -> &str { "first-disagreement" }

    fn decide(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let mut fork = rng.clone();
        let base = self.base.decide(view, legal, rng)?;
        if self.selected.get().is_none() && matches!(legal.request(), Request::Move)
            && let Some(other) = self.alternative.decide(view, legal, &mut fork)
            && other != base
        {
            let action = if self.intervene { other } else { base };
            let mask = if self.paired { Some(pair::candidates(legal, base, other)?) } else { None };
            if let Some(example) = Example::new(view, mask.as_ref().unwrap_or(legal), action) {
                self.selected.set((action, example)).ok()?;
                return Some(action);
            }
        }
        Some(base)
    }
}

fn collect(first: u64, count: u64, paired: bool) -> Result<(Vec<Example>, [usize; 4], Fnv1a), String> {
    let base = Student::decode(include_str!("../../tests/fixtures/student32.txt"))?;
    let alternative = Exchange::decode(include_str!("../../tests/fixtures/exchange48.txt"))?;
    let historical = porygon::policy::Policy::new(super::epoch64()?);
    let sets = Teams::gen9ou_sets()?;
    let mut digest = Fnv1a::new();
    digest.write(include_bytes!("contrast.rs"));
    digest.write(include_bytes!("pair.rs"));
    digest.write(&[paired as u8]);
    for player in [&base as &dyn Agent, &alternative, &historical, &Heuristic] {
        digest.write(&Manifest::gen9ou("pikapro-teams:sets", player.name()).hash());
    }
    let mut examples = Vec::new();
    let mut counts = [0; 4];
    for seed in first..first+count {
        digest.write(&seed.to_be_bytes());
        let draw = |key| sets.generate(porygon::contract::stream_seed(key, Stream::Teams));
        let teams = [draw(seed)?, draw(seed ^ OPPONENT_MASK)?];
        let me = SideId::BOTH[seed as usize % 2];
        let opponent: &dyn Agent = match (seed/2)%4 {
            0 => &historical, 1 => &Heuristic, 2 => &base, _ => &alternative,
        };
        let run = |intervene| {
            let agent = Intervention { base: &base, alternative: &alternative,
                selected: OnceLock::new(), intervene, paired };
            let mut players = [&agent as &dyn Agent, opponent];
            if me == SideId::P2 { players.swap(0,1); }
            let game = porygon::play_verified(&Runner::new(players), teams.clone(), seed)?;
            Ok::<_, String>((game, agent.selected.into_inner()))
        };
        let (left, a) = run(false)?;
        let (right, b) = run(true)?;
        let difference = left.decisions.iter().zip(&right.decisions).find(|(x,y)| x != y);
        let Some((x,y)) = difference else {
            if left != right { return Err(format!("unexplained divergence at {seed}")); }
            counts[0] += 1;
            continue;
        };
        let ((ca,ea),(cb,eb)) = a.zip(b).ok_or("missing intervention")?;
        if x.request != y.request || x.side != me || y.side != me
            || x.choice != pikapro_protocol::format_choice(&ca, 1)
            || y.choice != pikapro_protocol::format_choice(&cb, 1)
        {
            return Err(format!("intervention not executed at {seed}"));
        }
        let score = |winner: Option<SideId>| winner.map_or(1, |w| if w == me { 2 } else { 0 });
        match score(left.winner).cmp(&score(right.winner)) {
            std::cmp::Ordering::Equal => counts[1] += 1,
            std::cmp::Ordering::Greater => { counts[2] += 1; examples.push(ea); }
            std::cmp::Ordering::Less => { counts[3] += 1; examples.push(eb); }
        }
    }
    Ok((examples, counts, digest))
}

pub fn fit(paired: bool) -> Result<(), String> {
    let mut data = Vec::new();
    let mut total = [0; 4];
    let mut digest = Fnv1a::new();
    for i in 0..4 {
        let (examples, counts, part) = collect(304742400 + 32768*i, 16384, paired)?;
        for (n,c) in total.iter_mut().zip(counts) { *n += c; }
        digest.write(&part.digest());
        data.extend(examples);
        eprintln!("pairs={} unchanged={} tied={} base={} exchange={}",
            total.iter().sum::<usize>(),total[0],total[1],total[2],total[3]);
    }
    print!("{}", Student::fit(&mut data, true, digest.digest())?);
    Ok(())
}

#[test]
fn first_difference_is_the_selected_intervention() {
    let (examples, counts, _) = collect(304742400, 128, false).unwrap();
    assert_eq!(collect(304742400, 128, true).unwrap().1, counts);
    assert_eq!(counts.iter().sum::<usize>(), 128);
    assert_eq!(counts[2]+counts[3], examples.len());
    assert!(counts[2] > 0 && counts[3] > 0 && counts[1] > 0);
}
