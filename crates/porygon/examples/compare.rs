//! Matched score differences against a common opponent, one cluster per seed.

type SeedScores = Vec<(u64, f64)>;

fn scores(text: &str) -> Result<(&str, SeedScores), String> {
    let mut lines = text.lines();
    let fields: Vec<_> = lines.next().ok_or("missing header")?.split('\t').collect();
    let ["experimental-pairs-1", _, _, opponent] = fields.as_slice() else {
        return Err("invalid receipt".into());
    };
    if lines.next() != Some("seed\tA_as_p1\tA_as_p2") {
        return Err("invalid seat columns".into());
    }
    let mut pairs = Vec::new();
    let mut previous: Option<u64> = None;
    for line in lines {
        let mut fields = line.split('\t');
        let seed: u64 = fields.next().ok_or("missing seed")?.parse().map_err(|_| "bad seed")?;
        if previous.is_some_and(|p| p.checked_add(1) != Some(seed)) {
            return Err("noncontiguous seeds".into());
        }
        previous = Some(seed);
        let mut score = 0.0;
        for seat in ["p1", "p2"] {
            score += match fields.next() {
                Some(winner @ ("p1" | "p2")) => if winner == seat { 0.5 } else { 0.0 },
                Some("draw") => 0.25,
                _ => return Err("missing or invalid result".into()),
            };
        }
        if fields.next().is_some() {
            return Err("extra result".into());
        }
        pairs.push((seed, score));
    }
    Ok((opponent, pairs))
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let a = std::fs::read_to_string(args.next().ok_or("expected candidate [baseline]")?)
        .map_err(|e| e.to_string())?;
    let (opponent, candidate) = scores(&a)?;
    if candidate.is_empty() { return Err("no pairs".into()); }
    let n = candidate.len() as f64;
    let first = candidate[0].0;
    let repeated = candidate.iter().filter(|(seed, _)| {
        let reverse = seed ^ porygon::teams::OPPONENT_MASK;
        reverse >= first && reverse - first < candidate.len() as u64
    }).count();
    let radius = (40f64.ln() * (n + repeated as f64) / (2.0 * n * n)).sqrt();
    let Some(path) = args.next() else {
        let sum: f64 = candidate.iter().map(|p| p.1).sum();
        let score = sum / n;
        println!("{n} pairs, {} points, score {score:.5}, paired Hoeffding 95% [{:.5}, {:.5}]",
            sum * 2.0, (score - radius).max(0.0), (score + radius).min(1.0));
        return Ok(());
    };
    let b = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let (other, baseline) = scores(&b)?;
    if args.next().is_some() || opponent != other || candidate.len() != baseline.len() {
        return Err("expected two equal-length receipts against a common opponent".into());
    }
    let mut total = 0.0;
    let mut changed = 0;
    for ((seed, a), (other, b)) in candidate.into_iter().zip(baseline) {
        if seed != other {
            return Err("different seeds".into());
        }
        total += a - b;
        changed += usize::from(a != b);
    }
    let delta = total / n;
    let radius = 2.0 * radius;
    println!("{n} pairs vs {opponent}, {changed} changed scores, delta {delta:.5}, paired Hoeffding 95% [{:.5}, {:.5}]",
        (delta - radius).max(-1.0), (delta + radius).min(1.0));
    Ok(())
}

#[test]
fn read_swapped_winners_and_draws() {
    let header = "experimental-pairs-1\tid\ta\tb\nseed\tA_as_p1\tA_as_p2\n";
    let text = format!("{header}1\tp1\tp2\n2\tdraw\tp1\n");
    assert_eq!(scores(&text).unwrap(), ("b", vec![(1, 1.0), (2, 0.25)]));
    assert!(scores(&format!("{text}2\tp2\tp2\n")).is_err());
    assert!(scores(&format!("{header}1\tp2\n")).is_err());
}
