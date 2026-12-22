use super::{Bank, BattleRng, FIRST, Fnv1a, Format, OPTIONS, PAIRS, Result, Seed, Stream,
            Team, Teams, best, check, details_species, hex, interval::lower_at, lead,
            matrix, roster, simple::Simple, stream_seed, team};
use pikapro::{Battle, BattleOptions, Choice, SideId};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};
use porygon::{Manifest, Runner, Search, Shard, agent::Agent, exchange::Exchange, play_verified};
use std::{fs,io::{self,Write},thread};

const INPUT: &str = "4ad40d84ebe35b7dd7b56ed8382f5c38288f0109fd3b0316f3afdb1cadccc6b3";
const BASE: u64 = 724172800;
const SIZE: usize = 16384;
const WIDTH: usize = 18;
const ARMS: [&str;5] = ["fast","empirical","lead48","fitted","augmented"];
const CONTRASTS: [(usize,usize);6] = [(3,0),(3,1),(3,2),(4,0),(4,1),(4,3)];
const HEADER: &str = "pool\trival\tseed\tfast\tempirical\tlead48\tfitted\taugmented\tmissing\tp1\tp2\tturns\tdecisions\tdigest";
type Row = [f64; WIDTH];

#[derive(PartialEq, Debug)]
struct Preview {
    rows: [Row;6],
    incumbent: usize,
    missing: usize,
}

fn preview(bank: &Bank, prior: &lead::Lead, pair: [Team;2], seed: u64, side: SideId) -> Result<Preview> {
    let mut battle = Battle::new(Format::gen9_ou(),pair,
        BattleOptions::new(Seed::fast(stream_seed(seed,Stream::Battle)))).map_err(|e| format!("{e:?}"))?;
    let mut tracker = PublicTracker::for_format(battle.format());
    for event in battle.drain_events() { tracker.apply(&event); }
    let own = OwnOverlay::from_request(&battle.request_data(side));
    let legal = pikapro::legal::shown_actions(&battle,side,&own.revealed());
    let v = PlayerView::new(side,&tracker,&own);
    let mut rng = BattleRng::new(Seed::fast(1));
    let Some(Choice::Team(order)) = prior.decide(&v,&legal,&mut rng) else { return Err("missing Lead48".into()) };
    let mut missing = 0;
    let rows = std::array::from_fn(|i| {
        let mut row = [0.;WIDTH];
        row[..16].copy_from_slice(&lead::features(&v,i));
        if let Some([_,score]) = bank.0.get(&details_species(own.mons[i].species)) {
            row[16] = score.member;
            row[17] = score.lead;
        } else {
            missing += 1;
        }
        row
    });
    Ok(Preview { rows, incumbent:usize::from(order[0]), missing })
}

fn centered(rows: &[Row;6]) -> [Row;6] {
    let mean: Row = std::array::from_fn(|j| rows.iter().map(|r| r[j]).sum::<f64>()/6.);
    rows.map(|row| std::array::from_fn(|j| row[j]-mean[j]))
}

#[derive(Default)]
struct Fit {
    gram: [Row;WIDTH],
    rhs: Row,
    n: usize,
}

fn dot(a: &Row,b: &Row) -> f64 {
    a.iter().zip(b).map(|(x,y)| x*y).sum()
}

impl Fit {
    fn add(&mut self, rows: &[Row;6], outcomes: [f64;6]) {
        let center = outcomes.iter().sum::<f64>() / 6.;
        for (x,y) in centered(rows).iter().zip(outcomes) {
            for i in 0..WIDTH {
                for j in 0..WIDTH { self.gram[i][j] += x[i]*x[j]; }
                self.rhs[i] += x[i]*(y-center);
            }
            self.n += 1;
        }
    }

    fn weights(&self, width: usize) -> Result<Row> {
        let mut w = [0.;WIDTH];
        for _ in 0..160 {
            let prev = w;
            for i in 0..width {
                w[i] += (self.rhs[i]-dot(&self.gram[i],&prev))/(self.n as f64) - 0.001*prev[i];
            }
        }
        if w.iter().any(|v| !v.is_finite() || v.abs()>10.) { return Err("unstable lead fit".into()); }
        Ok(w)
    }
}

fn labels(a: &str, b: &str) -> Result<[f64;6]> {
    let mut scores = [0.;6];
    for seat in [a,b] {
        let values: Vec<_> = seat.split(',').collect();
        if values.len()!=OPTIONS+6 { return Err("incomplete slate".into()); }
        for (score,value) in scores.iter_mut().zip(&values[OPTIONS..]) {
            *score += match *value { "0" => 0., "1" => 0.25, "2" => 0.5, _ => return Err("bad score".into()) };
        }
    }
    Ok(scores)
}

fn fit(bank: &Bank, prior: &lead::Lead, file: &str) -> Result<[Row;2]> {
    let source = Teams::gen9ou_sets()?;
    let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
    let mut hash = Fnv1a::new();
    hash.write(text.as_bytes());
    if hex(&hash.digest())!=INPUT { return Err("expected original intervention matrix".into()); }
    let mut lines = text.lines().skip(1);
    let mut fit = Fit::default();
    for first in FIRST {
        for i in 0..PAIRS {
            let cols: Vec<_> = lines.next().ok_or("short matrix")?.split('\t').collect();
            let seed = first+i as u64;
            if cols.len()!=13 || cols[1]!=seed.to_string() { return Err("wrong matrix schedule".into()); }
            let key = first+(i*(OPTIONS+1)) as u64;
            let party = [team(&source,key)?,team(&source,key+OPTIONS as u64)?];
            let view = preview(bank,prior,party,seed,SideId::P1)?;
            if view.missing!=0 || best(view.rows.map(|r| r[0])).to_string()!=cols[5] ||
                best(view.rows.map(|r| r[17])).to_string()!=cols[7] {
                return Err(format!("preview mismatch at {seed}"));
            }
            fit.add(&view.rows,labels(cols[8],cols[9])?);
        }
    }
    if lines.next().is_some() { return Err("extra lead matrix rows".into()); }
    Ok([fit.weights(16)?,fit.weights(WIDTH)?])
}

struct Panel<'a> {
    bank: &'a Bank,
    models: [Row;2],
    prior: &'a lead::Lead,
    source: &'a Teams,
    pool: &'static str,
    peer: &'a dyn Agent,
    manifests: [Manifest;6],
}

struct ResultRow {
    line: String,
    scores: [u8;5],
    error: [f64;4],
    missing: usize,
}

impl Panel<'_> {
    fn evaluate(&self, seed: u64) -> Result<ResultRow> {
        let teams = [team(self.source,seed)?,team(self.source,seed+SIZE as u64)?];
        let v = preview(self.bank,self.prior,teams.clone(),seed,SideId::P1)?;
        let predictions = self.models.map(|w| centered(&v.rows).map(|x| dot(&w,&x)));
        let empirical = v.rows.map(|x| x[17]);
        let choices = [best(v.rows.map(|r| r[0])),best(empirical),v.incumbent,
                       best(predictions[0]),best(predictions[1])];
        let mut seats = [[0u8;6];2];
        let mut digest = Fnv1a::new();
        let (mut turns,mut decisions) = (0,0);
        for side in SideId::BOTH {
            for (i,score) in seats[side.index()].iter_mut().enumerate() {
                let fixed = matrix::Lead(i);
                let hero: &dyn Agent = &fixed;
                let agents = SideId::BOTH.map(|s| if side==s { hero } else { self.peer });
                let pair = SideId::BOTH.map(|s| teams[usize::from(s!=side)].clone());
                let game = play_verified(&Runner::new(agents),pair,seed)?;
                if matrix::lead(&game,side)?!=i { return Err(format!("wrong lead at {seed}")); }
                *score = game.winner.map_or(1,|s| 2*u8::from(s==side));
                turns += usize::from(game.turns);
                decisions += game.decisions.len();
                let tape = Shard::new(&self.manifests[i],seed,side==SideId::P2,game.outcome,
                    game.turns,game.decisions);
                digest.write(&tape.encode());
            }
        }
        let scores = choices.map(|i| seats[0][i]+seats[1][i]);
        let truth: [f64;6] = std::array::from_fn(|i| f64::from(seats[0][i]+seats[1][i])/4.);
        let center = truth.iter().sum::<f64>()/6.;
        let mean = empirical.iter().sum::<f64>()/6.;
        let error = [[0.;6],empirical.map(|x| (x-mean)/2.),predictions[0],predictions[1]]
            .map(|p| (0..6).map(|j| (truth[j]-center-p[j]).powi(2)).sum::<f64>()/6.);
        let [a,b] = seats.map(|row| row.map(|x| x.to_string()).join(","));
        let line = format!("{}\t{}\t{seed}\t{}\t{}\t{a}\t{b}\t{turns}\t{decisions}\t{}\n",
            self.pool,self.peer.name(),choices.map(|i| i.to_string()).join("\t"),v.missing,hex(&digest.digest()));
        Ok(ResultRow { line,scores,error,missing:v.missing })
    }

    fn rows(&self, first: u64) -> Result<Vec<ResultRow>> {
        thread::scope(|scope| {
            let mut jobs = Vec::new();
            for offset in (0..SIZE).step_by(SIZE/4) {
                let start = first+offset as u64;
                jobs.push(scope.spawn(move || (start..start+(SIZE/4) as u64)
                    .map(|seed| self.evaluate(seed)).collect::<Result<Vec<_>>>()));
            }
            let mut rows = Vec::with_capacity(SIZE);
            for job in jobs { rows.extend(job.join().map_err(|_| "lead worker panicked")??); }
            if rows.len()!=SIZE { return Err("incomplete opening panel".into()); }
            Ok(rows)
        })
    }
}

fn summarize(rows: &[ResultRow]) -> [bool;6] {
    let n = rows.len() as f64;
    let points: [usize;5] = std::array::from_fn(|i| rows.iter().map(|r| usize::from(r.scores[i])).sum());
    let mse: [f64;4] = std::array::from_fn(|i| rows.iter().map(|r| r.error[i]).sum::<f64>()/n);
    let missing: usize = rows.iter().map(|r| r.missing).sum();
    eprintln!("half_points={points:?} centered_mse={mse:?} missing={missing}");
    CONTRASTS.map(|(i,j)| {
        let mut hist = [0;9];
        for row in rows { hist[usize::from(4+row.scores[i]-row.scores[j])] += 1; }
        let gain = (points[i] as f64 - points[j] as f64)/(4.*n);
        let lower = lower_at(&hist,720.);
        eprintln!("{} vs {} gain={gain:.8} lower={lower:.8} hist={hist:?}",ARMS[i],ARMS[j]);
        lower>0.
    })
}

pub(super) fn run(bank: &Bank,file: &str) -> Result<()> {
    let prior = lead::Lead::decode(include_str!("../../tests/fixtures/lead48.txt"))?;
    let exchange = Exchange::decode(include_str!("../../tests/fixtures/exchange48.txt"))?;
    let duel = Search::default();
    let peers = [&Simple as &dyn Agent,&exchange,&duel];
    let models = fit(bank,&prior,file)?;
    eprintln!("lead-matrix-1 training={INPUT} models={models:?}");
    let pools = [("sets",Teams::gen9ou_sets()?),("uniform",Teams::gen9ou_uniform()?)];
    let mut seen = check(bank)?;
    let first = |p:usize,j:usize| BASE+3276800*(3*p+j) as u64;
    for (p,(_,source)) in pools.iter().enumerate() {
        for j in 0..peers.len() {
            let start = first(p,j);
            for k in start..start+2*SIZE as u64 {
                if !seen.insert(roster(source,k)?) { return Err(format!("repeated opening roster at {k}")); }
            }
        }
    }
    eprintln!("disjoint={} arms={ARMS:?} contrasts={CONTRASTS:?}",seen.len());
    drop(seen);
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out,"{HEADER}").map_err(|e| e.to_string())?;
    let mut digest = Fnv1a::new();
    for file in [include_bytes!("trainer.rs").as_slice(),include_bytes!("matrix.rs"),
                 include_bytes!("../roster.rs"),include_bytes!("catalog.rs"),include_bytes!("../arena/lead.rs"),
                 include_bytes!("../arena/simple.rs"),include_bytes!("../arena/interval.rs"),
                 super::FINGERPRINT.as_bytes(),prior.name().as_bytes()] { digest.write(file); }
    let mut counts = [0;6];
    for (p,(pool,source)) in pools.iter().enumerate() {
        for (j,peer) in peers.into_iter().enumerate() {
            let start = first(p,j);
            let manifests = std::array::from_fn(|i| Manifest::gen9ou(format!("pikapro-teams:{pool}"),
                format!("heuristic-v2-lead-{i}/{}",peer.name())));
            let panel = Panel { bank,models,prior:&prior,source,pool,peer,manifests };
            let rows = panel.rows(start)?;
            for r in &rows {
                digest.write(r.line.as_bytes());
                out.write_all(r.line.as_bytes()).map_err(|e| e.to_string())?;
            }
            out.flush().map_err(|e| e.to_string())?;
            eprintln!("first={start} pool={pool} rival={}",peer.name());
            for (n,passed) in counts.iter_mut().zip(summarize(&rows)) { *n += usize::from(passed); }
        }
    }
    eprintln!("verified={} digest={} passed={counts:?}",6*SIZE*12,hex(&digest.digest()));
    if counts!=[6;6] { return Err("incomplete lead gain".into()); }
    Ok(())
}

#[test]
fn seats_and_slot_offsets_preserve_half_credit() {
    let a = "2,2,2,2,2,2,2,2,0,1,2,1,0,1";
    let b = "0,0,0,0,0,0,0,0,0,0,0,2,2,1";
    assert_eq!(labels(a,b).unwrap(),[0.,0.25,0.5,0.75,0.5,0.5]);
    assert_eq!(labels(a,b),labels(b,a));
    assert!(labels(&a[2..],b).is_err());
    assert!(labels(a,&b.replace('2',"3")).is_err());
}

#[test]
fn only_within_roster_variation_can_train_the_head() {
    let mut rows = [[0.;WIDTH];6];
    for (i,row) in rows.iter_mut().enumerate() {
        row[0] = 4.;
        row[16] = i as f64 / 5.;
    }
    let mut fit = Fit::default();
    fit.add(&rows,[0.,0.,0.,0.5,0.5,0.5]);
    assert_eq!(fit.weights(16).unwrap(),[0.;WIDTH]);
    let w = fit.weights(WIDTH).unwrap();
    assert!(w[16]>0.);
    assert_eq!(w[0],0.);
    let mut other = Fit::default();
    other.add(&rows,[0.5,0.5,0.5,1.,1.,1.]);
    assert_eq!(other.weights(WIDTH).unwrap(),w);
}

#[test]
fn both_preview_seats_ignore_opposing_items_and_moves() {
    let bank = Bank::load(super::WEIGHTS).unwrap();
    let prior = lead::Lead::decode(include_str!("../../tests/fixtures/lead48.txt")).unwrap();
    let sets = Teams::gen9ou_sets().unwrap();
    let a = team(&sets,FIRST[0]).unwrap();
    let mut b = team(&sets,FIRST[0]+OPTIONS as u64).unwrap();
    let p = preview(&bank,&prior,[a.clone(),b.clone()],FIRST[0],SideId::P1).unwrap();
    for set in &mut b.sets { set.item = None; set.moves.swap(0,1); }
    assert_eq!(preview(&bank,&prior,[b,a],FIRST[1],SideId::P2).unwrap(),p);
    assert_eq!(best(p.rows.map(|r| r[0])),4);
    assert_eq!(best(p.rows.map(|r| r[17])),0);
    assert_eq!(p.missing,0);
}
