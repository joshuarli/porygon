use super::{Bank, BattleRng, FINGERPRINT, FIRST, Fnv1a, OPTIONS, PAIRS, Result, Team, Teams,
            hex, interval::lower_at, simple::Simple, team};
use pikapro::{Choice, LegalActions, Request, SideId};
use pikapro_view::PlayerView;
use porygon::{Manifest, Runner, Shard, agent::Agent, agents::Heuristic,
              engine::RecordedBattle, exchange::Exchange, play_verified};
use std::{io::{self,Write},thread};

const WORKERS: usize = 3;
const GAMES: usize = OPTIONS+6;
const HEADER: &str = "rival\tseed\tstat\tshuffled\tlearned\tfastest\tshuffled_lead\tlearned_lead\tp1\tp2\tturns\tdecisions\tdigest\n";
const ARMS: [&str;6] = ["first","stat","shuffled","learned","shuffled_lead","learned_lead"];

pub(super) struct Lead(pub(super) usize);

impl Agent for Lead {
    fn name(&self) -> &str { "heuristic-v2-lead" }

    fn decide(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let choice = Heuristic.decide(view,legal,rng)?;
        if !matches!(legal.request(),Request::TeamPreview { .. }) { return Some(choice); }
        let Choice::Team(mut order) = choice else { return None };
        let pos = order.iter().position(|&x| x as usize==self.0)?;
        order[..=pos].rotate_right(1);
        Some(Choice::Team(order))
    }
}

pub(super) fn lead(game: &RecordedBattle, me: SideId) -> Result<usize> {
    let decision = game.decisions.get(me.index()).ok_or("missing preview")?;
    if decision.side!=me || decision.request!=1 { return Err("preview drift".into()); }
    let order = decision.choice.strip_prefix("team ").ok_or("missing order")?.as_bytes();
    if order.len()!=6 || !(b'1'..=b'6').contains(&order[0]) { return Err("bad lead".into()); }
    Ok((order[0]-b'1') as usize)
}

struct Row {
    scores: [u8;6],
    turns: usize,
    decisions: usize,
    line: String,
}

fn game_pair(source: &Teams, bank: &Bank, rival: &dyn Agent, manifests: &[Manifest;GAMES],
             first: u64, offset: usize) -> Result<Row> {
    let seed = first+offset as u64;
    let key = first+(offset*(OPTIONS+1)) as u64;
    let teams = (0..OPTIONS).map(|i| team(source,key+i as u64)).collect::<Result<Vec<_>>>()?;
    let ([stat,shuffled,learned],[a,b]) = bank.select(&teams)?;
    let foe = team(source,key+OPTIONS as u64)?;
    let mut fast = None;
    let mut totals = [0;6];
    let mut digest = Fnv1a::new();
    let (mut turns,mut decisions) = (0,0);
    let mut seats = [String::new(),String::new()];
    for me in SideId::BOTH {
        let mut values = [0;GAMES];
        let mut original = None;
        for i in 0..GAMES {
            let (hero,own): (&dyn Agent,&Team);
            let intervention;
            if i<OPTIONS {
                hero = &Heuristic;
                own = &teams[i];
            } else {
                intervention = Lead(i-OPTIONS);
                hero = &intervention;
                own = &teams[0];
            }
            let agents = SideId::BOTH.map(|side| if side==me { hero } else { rival });
            let parties = SideId::BOTH.map(|side| if side==me { own.clone() } else { foe.clone() });
            let game = play_verified(&Runner::new(agents),parties,seed)?;
            if i==0 {
                let base = lead(&game,me)?;
                if *fast.get_or_insert(base)!=base { return Err("fastest changed seats".into()); }
                original = Some(game.clone());
            } else if i>=OPTIONS {
                let slot = i-OPTIONS;
                if lead(&game,me)?!=slot || (fast==Some(slot) && original.as_ref()!=Some(&game)) {
                    return Err("lead intervention drift".into());
                }
            }
            values[i] = game.winner.map_or(1,|s| 2*u8::from(s==me));
            turns += usize::from(game.turns);
            decisions += game.decisions.len();
            let tape = Shard::new(&manifests[i],seed,me==SideId::P2,game.outcome,game.turns,game.decisions);
            digest.write(&tape.encode());
        }
        seats[me.index()] = values.map(|s| s.to_string()).join(",");
        for (total,j) in totals.iter_mut().zip([0,stat,shuffled,learned,OPTIONS+a,OPTIONS+b]) {
            *total += values[j];
        }
    }
    let fast = fast.ok_or("missing baseline")?;
    let line = format!("{}\t{seed}\t{stat}\t{shuffled}\t{learned}\t{fast}\t{a}\t{b}\t{}\t{}\t{turns}\t{decisions}\t{}\n",
        rival.name(),seats[0],seats[1],hex(&digest.digest()));
    Ok(Row { scores: totals, turns, decisions, line })
}

fn window(bank: &Bank, first: u64, rival: &dyn Agent, count: usize) -> Result<Vec<Row>> {
    let manifests = std::array::from_fn(|i| {
        let policy = if i<OPTIONS { Heuristic.name().to_string() } else { format!("heuristic-v2-lead-{}",i-OPTIONS) };
        Manifest::gen9ou(format!("experimental-roster-1:{first}:{i}"),format!("{policy}/{}",rival.name()))
    });
    thread::scope(|scope| {
        let tasks = (0..WORKERS).map(|worker| scope.spawn({
            let manifests = &manifests;
            move || {
                let source = Teams::gen9ou_sets()?;
                (worker*count/WORKERS..(worker+1)*count/WORKERS).map(|i| {
                    game_pair(&source,bank,rival,manifests,first,i)
                        .map_err(|error| format!("draw {}: {error}",first+i as u64))
                }).collect::<Result<Vec<_>>>()
            }
        })).collect::<Vec<_>>();
        let mut rows = Vec::new();
        for task in tasks { rows.extend(task.join().map_err(|_| "worker panicked")??); }
        if rows.len()!=count { return Err("missing pair".into()); }
        Ok(rows)
    })
}

fn summary(rows: &[Row]) -> [bool;2] {
    let n = rows.len() as f64;
    let total: [usize;6] = std::array::from_fn(|i| rows.iter().map(|r| usize::from(r.scores[i])).sum());
    let turns: usize = rows.iter().map(|r| r.turns).sum();
    let decisions: usize = rows.iter().map(|r| r.decisions).sum();
    eprintln!("draws={} half_points={total:?} turns={turns} decisions={decisions}",rows.len());
    let mut passed = [true;2];
    for (i,j) in [(3,0),(3,1),(3,2),(5,0),(5,4)] {
        let mut hist = [0;9];
        for row in rows { hist[usize::from(4+row.scores[i]-row.scores[j])] += 1; }
        let gain = (total[i] as f64-total[j] as f64)/(4.*n);
        let variance = hist.iter().enumerate().map(|(k,&c)| c as f64*(k as f64/4.-1.-gain).powi(2)).sum::<f64>();
        let se = (variance/(n*(n-1.))).sqrt();
        let lower = lower_at(&hist,300.);
        eprintln!("{} vs {} gain={gain:.8} se={se:.8} lower={lower:.8} hist={hist:?}",ARMS[i],ARMS[j]);
        passed[usize::from(i==5)] &= lower>0.;
    }
    passed
}

pub(super) fn run(bank: &Bank) -> Result<()> {
    let exchange = Exchange::decode(include_str!("../../tests/fixtures/exchange48.txt"))?;
    let mut digest = Fnv1a::new();
    for input in [include_bytes!("../roster.rs").as_slice(),include_bytes!("catalog.rs"),include_bytes!("matrix.rs"),
                  include_bytes!("../arena/simple.rs"),include_bytes!("../arena/interval.rs"),
                  include_bytes!("../../../../Cargo.lock"),FINGERPRINT.as_bytes(),HEADER.as_bytes()] {
        digest.write(input);
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    out.write_all(HEADER.as_bytes()).map_err(|e| e.to_string())?;
    let mut passed = [true;2];
    eprintln!("roster-1 weights={FINGERPRINT} workers={WORKERS} arms={ARMS:?}");
    for (first,rival) in FIRST.into_iter().zip([&Heuristic as &dyn Agent,&Simple,&exchange]) {
        let rows = window(bank,first,rival,PAIRS)?;
        for r in &rows {
            out.write_all(r.line.as_bytes()).map_err(|e| e.to_string())?;
            digest.write(r.line.as_bytes());
        }
        out.flush().map_err(|e| e.to_string())?;
        eprintln!("first={first} rival={}",rival.name());
        for (ok,result) in passed.iter_mut().zip(summary(&rows)) { *ok &= result; }
    }
    eprintln!("verified={} digest={} roster={} lead={}",PAIRS*GAMES*2*FIRST.len(),hex(&digest.digest()),passed[0],passed[1]);
    if !passed.into_iter().all(|x| x) { return Err("incomplete roster or lead gain".into()); }
    Ok(())
}

#[test]
fn seat_and_preview_interventions_repeat_on_complete_slates() {
    let bank = Bank::load(super::WEIGHTS).unwrap();
    let rows = window(&bank,629145600,&Simple,3).unwrap();
    let source = Teams::gen9ou_sets().unwrap();
    for (i,row) in rows.iter().enumerate() {
        let teams = (0..OPTIONS).map(|j| team(&source,629145600+(i*(OPTIONS+1)+j) as u64).unwrap())
            .collect::<Vec<_>>();
        assert!(bank.select(&teams[..OPTIONS-1]).is_err());
        let fields = row.line.split_whitespace().collect::<Vec<_>>();
        assert_eq!(fields.len(),HEADER.split_whitespace().count());
        for side in [8,9] {
            let payoffs = fields[side].split(',').collect::<Vec<_>>();
            assert_eq!(payoffs.len(),GAMES);
            assert_eq!(payoffs[0],payoffs[OPTIONS+fields[5].parse::<usize>().unwrap()]);
        }
    }
    let again = window(&bank,629145600,&Simple,3).unwrap();
    for (a,b) in rows.iter().zip(again) { assert_eq!(a.line,b.line); }
}
