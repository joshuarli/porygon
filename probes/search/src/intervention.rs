use super::{Fnv1a, OwnMoves, PlayerView, Policy, SlotAction, Teams, arena::belief::Prior,
    close_alternative, hex, reanalysis::{self, CONTROL}};
use pikapro::{SideId, data::MoveCategory};
use porygon::Shard;
use std::{fs::File, io::Read, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const COMMAND: &str = "learn-visits";
pub const HELP: &str = "porygon-search learn-visits TRAIN HOLDOUT
  Verify the two complete reanalysis TSVs, fit on 360448000 and score on 363724800.
  Print coefficients and paired estimates. Exit 1 if the lower bound is nonpositive.
  Ctrl-C discards the unreported window after the current request (130), twice stops immediately.
  Example: porygon-search learn-visits train.tsv holdout.tsv";

const D: usize = 10;
type Features = [f64; D];

struct Row {
    features: Features,
    margins: [f64; 2],
}

impl Row {
    fn benefit(&self) -> f64 { (self.margins[0] + self.margins[1]) / 2. }
}

fn margin(raw: &str) -> Result<f64> {
    if raw.len() != 16 || !raw.bytes().all(|c| matches!(c, b'0'..=b'2')) {
        return Err("expected eight doubled score pairs".into());
    }
    Ok(raw.as_bytes().chunks_exact(2).map(|x| f64::from(x[1]) - f64::from(x[0])).sum::<f64>() / 16.)
}

pub(super) fn indicators(v: &PlayerView<'_>, action: SlotAction) -> Result<[f64; 4]> {
    match action {
        SlotAction::Switch(_) => Ok([1., 0., 0., 0.]),
        SlotAction::Move { index, gimmick, .. } => {
            let OwnMoves::Moves(moves) = v.own.active[0].ok_or("no active")?.moves
                else { return Err("unavailable move menu".into()) };
            let m = v.public.config.dex.move_(moves.get(index as usize).ok_or("unknown move")?.id);
            Ok([0., f64::from(gimmick.is_some()), f64::from(m.priority > 0),
                f64::from(m.category == MoveCategory::Status)])
        }
        SlotAction::Pass => Err("pass cannot be a candidate".into()),
    }
}

fn samples(raw: &str) -> Result<Vec<(u32, f64)>> {
    let mut output = Vec::new();
    for (i,s) in raw.split(',').enumerate() {
        let (n,score) = s.split_once(':').ok_or("missing return")?;
        let visits: u32 = n.parse()?;
        let sum = f64::from(score.parse::<f32>()?);
        if i >= Policy::Visits22k.budget().0 || visits == 0 || !(0.0..=f64::from(visits)).contains(&sum) {
            return Err("invalid visit count or return".into());
        }
        output.push((visits, sum));
    }
    Ok(output)
}

fn contrasts(leader: &str, runner: &str) -> Result<[f64; 6]> {
    let a = samples(leader)?;
    let b = samples(runner)?;
    if a.len() != b.len() { return Err("unpaired samples".into()); }
    let n = a.len() as f64;
    let mut shares = [0.; 2];
    let mut totals = [0.; 2];
    let mut visits = [0.; 2];
    let mut worst = [1f64; 2];
    let (mut diff, mut square, mut wins) = (0., 0., 0.);
    for (i, (first, second)) in a.into_iter().zip(b).enumerate() {
        let work = Policy::Visits22k.iterations(i);
        if first.0.checked_add(second.0).is_none_or(|count| count > work) {
            return Err("visit counts exceed budget".into());
        }
        let mut values = [0.; 2];
        for (j, (count, sum)) in [first, second].into_iter().enumerate() {
            let count = f64::from(count);
            shares[j] += count / f64::from(work);
            totals[j] += sum;
            visits[j] += count;
            values[j] = sum / count;
            worst[j] = worst[j].min(values[j]);
        }
        let gap = values[1] - values[0];
        diff += gap;
        square += gap * gap;
        wins += f64::from(gap > 0.) + 0.5 * f64::from(gap == 0.);
    }
    if shares[1] > shares[0] || !close_alternative(shares[0], shares[1]) {
        return Err("expected ordered close alternatives".into());
    }
    let mean = diff/n;
    Ok([(shares[1]/shares[0]).ln(), mean, worst[1] - worst[0], (square/n - mean*mean).max(0.).sqrt(),
        wins/n, totals[1]/visits[1] - totals[0]/visits[0]])
}

fn observation(source: &Teams, prior: &Prior, tape: &Shard, me: SideId, line: &str) -> Result<Option<Row>> {
    let mut fields = line.splitn(4, '\t');
    if fields.next() != Some(&tape.match_seed.to_string()) || fields.next() != Some(&format!("{me:?}"))
        || fields.next() != Some(&tape.match_id.to_string()) { return Err("wrong game identity".into()); }
    let data = fields.next().ok_or("missing decision")?;
    let fields = data.split('\t').collect::<Vec<_>>();
    let [request, turn, pool_a, pool_b, leader, a, runner, b, first, second] = fields.as_slice()
        else { return Err("wrong decision columns".into()); };
    let request = request.parse::<u32>()?;
    let row = reanalysis::first(source, prior, tape, me, |step, v, shown, pools| {
        if step != request { return Ok(None); }
        if v.turn().to_string() != *turn || pool_a.parse::<usize>()? != pools[0].len()
            || pool_b.parse::<usize>()? != pools[1].len() { return Err("incorrect pool or turn".into()); }
        let action = |index: &str| -> Result<SlotAction> {
            shown.slot(0).get(index.parse::<usize>()?).copied().ok_or_else(|| "unlisted action".into())
        };
        let candidates = [action(leader)?, action(runner)?];
        if candidates[0] == candidates[1] || !reanalysis::supported(me, pools, &candidates) {
            return Err("invalid paired actions".into());
        }
        let mut x = [0.; D];
        x[..6].copy_from_slice(&contrasts(a,b)?);
        let left = indicators(v, candidates[0])?;
        let right = indicators(v, candidates[1])?;
        for j in 0..4 { x[j+6] = right[j] - left[j]; }
        Ok(Some(Row { features: x, margins: [margin(first)?, margin(second)?] }))
    })?;
    if row.is_none() && data != reanalysis::EMPTY { return Err("missing supported request".into()); }
    Ok(row)
}

fn window(source: &Teams, prior: &Prior, start: u64, file: &Path) -> Result<Vec<Option<Row>>> {
    let mut data = String::new();
    File::open(file)?.take(1 << 20).read_to_string(&mut data)?;
    if data.len() == 1 << 20 { return Err("label window too large".into()); }
    let mut lines = data.lines();
    if lines.next() != Some(reanalysis::HEADER) { return Err("invalid reanalysis header".into()); }
    let mut rows = Vec::new();
    for (side,tape) in reanalysis::games(&CONTROL, start..start+128)? {
        reanalysis::checkpoint();
        let line = lines.next().ok_or("truncated label window")?;
        rows.push(observation(source, prior, &tape, side, line)
            .map_err(|e| format!("{} {side:?}: {e}", tape.match_seed))?);
    }
    if lines.next().is_some() { return Err("extra game".into()); }
    let mut id = Fnv1a::new();
    id.write(data.as_bytes());
    eprintln!("verified {start} {}", hex(&id.digest()));
    Ok(rows)
}

pub(super) struct Model<const N: usize> {
    pub(super) intercept: f64,
    pub(super) slopes: [f64;N],
}

pub(super) fn dot<const N: usize>(a: &[f64; N], b: &[f64; N]) -> f64 {
    a.iter().zip(b).map(|(x,y)| x*y).sum()
}

fn fit(data: &[Option<Row>]) -> Result<Model<D>> {
    ridge(data.iter().flatten().map(|r|(r.features,r.benefit())),20.)
}

pub(super) fn ridge<const N: usize>(data: impl Clone + Iterator<Item=([f64;N],f64)>,
                                   penalty: f64) -> Result<Model<N>> {
    let rows = || data.clone();
    let n = rows().count() as f64;
    if n < 2. { return Err("insufficient training data".into()); }
    let y = rows().map(|(_,y)|y).sum::<f64>() / n;
    let means: [f64;N] = std::array::from_fn(|j| rows().map(|(x,_)|x[j]).sum::<f64>() / n);
    let scales: [f64;N] = std::array::from_fn(|j| {
        let variance = rows().map(|(x,_)|(x[j] - means[j]).powi(2)).sum::<f64>() / n;
        if variance == 0. { 1. } else { variance.sqrt() }
    });
    let mut gram = [[0.; N]; N];
    let mut rhs = [0.; N];
    for (features,benefit) in data {
        let x: [f64;N] = std::array::from_fn(|j| (features[j] - means[j])/scales[j]);
        for i in 0..N {
            rhs[i] += x[i] * (benefit - y);
            for j in 0..N { gram[i][j] += x[i] * x[j]; }
        }
    }
    let mut slopes = solve(gram, rhs, penalty)?;
    for i in 0..N { slopes[i] /= scales[i]; }
    Ok(Model { intercept: y - dot(&means, &slopes), slopes })
}

pub(super) fn solve<const N: usize>(mut gram: [[f64; N]; N], mut rhs: [f64; N],
                                     penalty: f64) -> Result<[f64; N]> {
    for i in 0..N {
        gram[i][i] += penalty;
        let pivot = gram[i][i];
        if !pivot.is_finite() || pivot <= 0. { return Err("invalid ridge system".into()); }
        for k in i+1..N {
            let factor = gram[k][i] / pivot;
            rhs[k] -= rhs[i] * factor;
            for j in i+1..N { gram[k][j] -= gram[i][j] * factor; }
        }
    }
    let mut slopes = [0.; N];
    for i in (0..N).rev() {
        let residual = rhs[i] - dot(&slopes, &gram[i]);
        slopes[i] = residual / gram[i][i];
    }
    Ok(slopes)
}

fn lower(deltas: &[f64]) -> f64 {
    lower_at(deltas, 20.)
}

pub(super) fn lower_at(deltas: &[f64], threshold: f64) -> f64 {
    let (mut left, mut right) = (-1., 1.);
    for _ in 0..48 {
        let d = (left + right) / 2.;
        let evidence = (1..100).map(|k| {
            let lambda = f64::from(k) / (100. * (1. + d));
            deltas.iter().map(|x| (lambda * (x-d)).ln_1p()).sum::<f64>().exp()
        }).sum::<f64>() / 99.;
        if evidence >= threshold { left = d; } else { right = d; }
    }
    left
}

pub(super) fn estimate(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let se = (xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n * (n-1.))).sqrt();
    (mean, se)
}

fn evaluate(name: &str, data: &[Option<Row>], model: &Model<D>) -> Result<f64> {
    let mut counts = [0u32; 3];
    let mut switches = [0u32; 3];
    let mut errors = [0.; 2];
    let mut agreement = Vec::new();
    let mut deltas = Vec::new();
    let sign = |x: f64| usize::from(x >= 0.) + usize::from(x > 0.);
    for pair in data.chunks_exact(2) {
        let (mut signed, mut seats, mut gain) = (0., 0., 0.);
        for row in pair.iter().flatten() {
            let result = sign(row.margins[0] * row.margins[1]);
            counts[result] += 1;
            signed += result as f64 - 1.;
            seats += 1.;
            let y = row.benefit();
            let predicted = model.intercept + dot(&model.slopes, &row.features);
            errors[0] += y*y;
            errors[1] += (predicted - y).powi(2);
            if predicted > 0.02 {
                switches[sign(y)] += 1;
                gain += y;
            }
        }
        if seats > 0. { agreement.push(signed/seats); }
        deltas.push(gain / 2.);
    }
    if agreement.len() < 2 { return Err("too few contributing seeds".into()); }
    let roots = counts.iter().sum::<u32>();
    let (signed, signed_se) = estimate(&agreement);
    let (gain,se) = estimate(&deltas);
    let bound = lower(&deltas);
    let [zero, ridge] = errors.map(|x| (x / f64::from(roots)).sqrt());
    println!("{name} roots={roots} missing={} seeds={} opposite_tied_same={counts:?} signed={signed:.6} se={signed_se:.6}",
        data.len() - roots as usize, agreement.len());
    println!("{name} rmse_zero={zero:.6} rmse_ridge={ridge:.6} switched_worse_equal_better={switches:?}");
    println!("{name} all_seeds={} gain={gain:.6} se={se:.6} lower={bound:.6}", deltas.len());
    Ok(bound)
}

pub fn run(train: &Path, holdout: &Path) -> Result<()> {
    reanalysis::watch_signals()?;
    let source = Teams::gen9ou_sets()?;
    let prior = Prior::generate(&source)?;
    let training = window(&source, &prior, CONTROL.windows[0], train)?;
    let model = fit(&training)?;
    let evaluation = window(&source, &prior, CONTROL.windows[1], holdout)?;
    reanalysis::checkpoint();
    println!("intercept={} slopes={:?}", model.intercept, model.slopes);
    evaluate("train", &training, &model)?;
    if evaluate("holdout", &evaluation, &model)? <= 0. {
        return Err("no supported gain over Visits".into());
    }
    Ok(())
}

#[test]
fn parses_only_paired_scores_and_ordered_visits() {
    assert_eq!(margin("0202020202020202").unwrap(), 1.);
    assert_eq!(margin("2121212121212121").unwrap(), -0.5);
    for raw in ["", "0202", "0202020202020203", "02020202020202020"] { assert!(margin(raw).is_err()); }
    let x = contrasts("1000:500,500:300","800:600,500:100").unwrap();
    assert!((x[1] + 0.075).abs() < 1e-14);
    assert!((x[2] + 0.3).abs() < 1e-14);
    assert!((x[3] - 0.325).abs() < 1e-14);
    assert_eq!(x[4], 0.5);
    for raw in ["0:0", "901:400", "1:1", "900:901", "900:NaN", "900:inf", "900:1,900:2"] {
        assert!(contrasts("900:450", raw).is_err());
    }
    assert!(contrasts("3000:2222", "3000:2222").is_err());
}

#[test]
fn ridge_shrinks_slopes_and_centers_the_intercept() {
    let row = |z: f64| {
        let mut features = [0.; D];
        features[0] = 2. + 3.*z;
        features[1] = 12.;
        Some(Row { features, margins: [0.25 + 0.5*z; 2] })
    };
    let model = fit(&[row(-1.), None, row(1.)]).unwrap();
    assert!((model.slopes[0] - 1./66.).abs() < 1e-14);
    assert_eq!(model.slopes[1], 0.);
    assert!((model.intercept + 2.*model.slopes[0] - 0.25).abs() < 1e-14);
    assert!(lower(&[0.; 128]) < 0.);
    assert!(lower(&[0.25; 128]) > 0.);
}

#[test]
fn corrupted_identity_menu_or_pool_is_rejected() {
    let source = Teams::gen9ou_sets().unwrap();
    let prior = Prior::generate(&source).unwrap();
    let (me, tape) = reanalysis::games(&CONTROL, 360448000..360448001).unwrap().remove(0);
    let observe = |row: &str| observation(&source, &prior, &tape, me, row);
    let start = format!("360448000\tP1\t{}\t", tape.match_id);
    let trials = "1020022000202020";
    let row = format!("{start}2\t1\t3\t3\t0\t400:300\t4\t375:300\t{trials}\t{trials}");
    assert!(observe(&row).unwrap().is_some());
    assert!(observe(&row.replace("P1", "P2")).is_err());
    assert!(observe(&row.replace("3\t3", "3\t4")).is_err());
    assert!(observe(&row.replace("\t4\t", "\t90\t")).is_err());
    assert!(observe(&row.replace("\t4\t", "\t0\t")).is_err());
    assert!(observe(&format!("{start}{}", reanalysis::EMPTY)).unwrap().is_none());
}
