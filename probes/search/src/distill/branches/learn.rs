use super::{Example, Fnv1a, Game, Result, Study, Target, WIDTH, fit, hex, verify};
use crate::intervention::{Model,dot,estimate,lower_at,ridge};
use std::{fs,io::{BufWriter,Write},path::Path};

type Judge = Model<WIDTH>;

fn delta(row: &Example) -> f64 { row.scores[1]-row.scores[0] }

fn train(games: &[(u64,Game)]) -> Result<Judge> {
    ridge(games.iter().flat_map(|(_,g)|g.iter().flatten()).map(|row|(row.x,delta(row))),100.)
}

fn evaluate(game: &Game, model: &Judge) -> ([usize;2],[f64;2]) {
    let mut overrides = [0;2];
    let mut gains = [0.;2];
    for row in game.iter().flatten() {
        let predicted = model.intercept+dot(&model.slopes,&row.x);
        for (i,take) in [predicted>0.,row.x[9]<0.].into_iter().enumerate() {
            if take {
                overrides[i]+=1;
                gains[i]+=delta(row)/2.;
            }
        }
    }
    (overrides,gains)
}

fn eligible(n: usize, lower: f64) -> bool { n>=64 && lower>0. }

fn digest(games: &[(u64,Game)]) -> String {
    let mut hash = Fnv1a::new();
    hash.write(include_bytes!("learn.rs"));
    for (seed,game) in games {
        hash.write(&seed.to_le_bytes());
        for seat in game {
            hash.write(&[u8::from(seat.is_some())]);
            if let Some(row) = seat {
                for item in row.x.iter().chain(&row.scores) { hash.write(&item.to_le_bytes()); }
            }
        }
    }
    hex(&hash.digest())
}

fn report(target: Target, model: &Judge, training: &[(u64,Game)], test: &[(u64,Game)], dir: &Path) -> Result<()> {
    let mut out = fs::File::create_new(dir.join("model.txt"))?;
    let tag=match target { Target::Close=>"paired-filter-1", Target::Tera=>"paired-tera-1" };
    writeln!(out,"{tag} train={} test={}",digest(training),digest(test))?;
    writeln!(out,"intercept={} slopes={:?}",model.intercept,model.slopes)?;
    let mut table = BufWriter::new(fs::File::create_new(dir.join("diagnostic.tsv"))?);
    writeln!(table,"seed\tpairs\tfitted_changes\tconserve_changes\tfitted_gain\tconserve_gain")?;
    let mut counts = [0;2];
    let mut samples = [Vec::new(),Vec::new()];
    for (seed,game) in test {
        let (changes,gains) = evaluate(game,model);
        for i in 0..2 {
            counts[i]+=changes[i];
            samples[i].push(gains[i]);
        }
        writeln!(table,"{seed}\t{}\t{}\t{}\t{}\t{}",game.iter().flatten().count(),
                 changes[0],changes[1],gains[0],gains[1])?;
    }
    table.flush()?;
    for (i,label) in ["fitted","conservation"].into_iter().enumerate() {
        let (mean,se) = estimate(&samples[i]);
        let lower = lower_at(&samples[i],400.);
        let changes = counts[i];
        writeln!(out,"{label} draws={} changes={changes} mean={mean:.8} se={se:.8} lower={lower:.8} proceed={}",
                 samples[i].len(),eligible(changes,lower))?;
    }
    Ok(())
}

pub(super) fn run(study: &Study, parents: &Path, branches: &Path, held: &Path, pairs: &Path, dir: &Path) -> Result<()> {
    fit::publish(dir,|path| {
        let training = verify(study,"train",parents,branches)?;
        let model = train(&training)?;
        let test = verify(study,"test",held,pairs)?;
        report(study.target,&model,&training,&test,path)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(tera: f64, scores: [f64;2]) -> Example {
        let mut x = [0.;WIDTH];
        x[9] = tera;
        Example { x,scores }
    }

    #[test]
    fn keep_both_seats_in_the_denominator_and_leave_tied_predictions_alone() {
        let model = Judge { intercept:0.,slopes:[0.;WIDTH] };
        let one = [Some(example(-1.,[0.5,1.])),None];
        assert_eq!(evaluate(&one,&model),([0,1],[0.,0.25]));
        assert_eq!(evaluate(&[None,None],&model),([0;2],[0.;2]));
        let mixed = [Some(example(-1.,[0.,1.])),Some(example(1.,[1.,0.]))];
        let model = Judge { intercept:0.5,slopes:[0.;WIDTH] };
        assert_eq!(evaluate(&mixed,&model),([2,1],[0.,0.5]));
        assert!(!eligible(64,0.) && !eligible(63,0.02) && eligible(64,0.02));
    }

    #[test]
    fn ridge_uses_paired_terminal_differences_and_penalty_one_hundred() {
        let training = [(1,[Some(example(-1.,[1.,0.])),Some(example(1.,[0.,1.]))])];
        let model = train(&training).unwrap();
        assert_eq!(model.intercept,0.);
        assert_eq!(model.slopes[9],2./102.);
        assert_eq!(evaluate(&training[0].1,&model),([1,1],[0.5,-0.5]));
        assert!(train(&[(1,[None,None])]).is_err());
    }
}
