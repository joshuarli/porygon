use super::{Class, FIT, Pool, Result, continuations, distribution, features, key, reanalysis::{self,Dataset}};
use pikapro::{PokemonSet, Request, data::SpeciesId};
use pikapro_protocol::details_species;
use porygon::Teams;
use std::{collections::HashMap, fmt::Write};

const V9: Dataset = Dataset {
    directory: "v9-paced",
    pairs: 128,
    windows: [416153600,419430400],
    manifest: "d0ba656464c1fdef1f99c7447db92945d584f38d0c4b51a076af513da9bcdd1c",
};

pub(crate) fn sets(source: &Teams, n: u64, displayed: bool)
    -> std::result::Result<HashMap<SpeciesId,Vec<PokemonSet>>,String> {
    let mut sets = HashMap::<_,Vec<_>>::new();
    for seed in 72000..72000+n {
        for set in source.generate(seed)?.sets {
            let id = if displayed { details_species(set.species) } else { set.species };
            sets.entry(id).or_default().push(set);
        }
    }
    Ok(sets)
}

pub(super) fn empirical(classes: &[&Class]) -> Vec<f64> {
    let n = classes.iter().map(|c| c.members.len()).sum::<usize>() as f64;
    classes.iter().map(|c| c.members.len() as f64 / n).collect()
}

fn metrics(p: &[f64], truth: Option<usize>, systematic: bool) -> [f64;3] {
    let real = truth.map_or(0.,|i| p[i]);
    let norm = p.iter().map(|x| x*x).sum::<f64>();
    let loss = 1. + norm - 2.*real;
    if systematic {
        let variance = p.iter().map(|x| {
            let f = (5.*x).fract();
            f * (1.-f)
        }).sum::<f64>() / 25.;
        [loss,loss+variance,(5.*real).min(1.)]
    } else {
        [loss,loss+(1.-norm)/5.,1.-(1.-real).powi(5)]
    }
}

#[derive(Default)]
struct Pair {
    requests: usize,
    covered: [usize;3],
    represented: [usize;3],
    aliases: usize,
    common: usize,
    scores: [[f64;3];5],
}

fn evaluate(source: &Teams, pools: &[Pool;3], dataset: &Dataset, out: &mut String) -> Result<()> {
    let games = reanalysis::games(dataset,0..u64::MAX)?;
    if games.len() != 4*dataset.pairs as usize { return Err("wrong archive size".into()); }
    for games in games.chunks_exact(2) {
        reanalysis::checkpoint();
        let seed = games[0].1.match_seed;
        if games[1].1.match_seed != seed || games[0].0 == games[1].0 { return Err("missing seat".into()); }
        let mut result = Pair::default();
        for (me,tape) in games {
            let teams = continuations::matchup(source,seed)?;
            let fixed = teams[me.foe().index()].sets.iter().cloned().map(key).collect::<Vec<_>>();
            continuations::replay(teams,tape,*me,|_,v,legal,_,choice| {
                if choice.is_none() || legal.request() != Request::Move || legal.slot(0).len() < 2 {
                    return Ok(());
                }
                let side = v.foe_side();
                let (row,mon) = side.active(0).ok_or("no opposing active")?;
                if mon.is_fainted() { return Ok(()); }
                result.requests += 1;
                let active = pools.each_ref().map(|p| p.candidates(mon));
                for (i,pool) in pools.iter().enumerate() {
                    if side.mons.len()==6 && side.mons.iter().all(|m| !pool.candidates(m).is_empty()) {
                        result.covered[i] += 1;
                    }
                }
                let truth = fixed.get(row as usize).ok_or("bad preview row")?;
                let index = active.each_ref().map(|classes| classes.iter().position(|c| c.set==*truth));
                result.aliases += usize::from(index[0].is_none() && index[1].is_some());
                for (n,i) in result.represented.iter_mut().zip(index) { *n += usize::from(i.is_some()); }
                if active.iter().any(Vec::is_empty) { return Ok(()); }
                result.common += 1;
                let rows = active[2].iter().map(|c| features(v,mon,c)).collect::<Vec<_>>();
                let weights = distribution(&FIT,&rows);
                let [a,b,c] = std::array::from_fn(|i| metrics(&empirical(&active[i]),index[i],false));
                let scores = [a,b,c,metrics(&weights,index[2],false),metrics(&weights,index[2],true)];
                for (dst,src) in result.scores.iter_mut().zip(scores) {
                    for (x,y) in dst.iter_mut().zip(src) { *x += y; }
                }
                Ok(())
            })?;
        }
        if result.common==0 { return Err(format!("no shared requests at {seed}").into()); }
        write!(out,"{}\t{seed}\t{}",dataset.directory,result.requests)?;
        for count in result.covered.into_iter().chain(result.represented) { write!(out,"\t{count}")?; }
        write!(out,"\t{}\t{}",result.aliases,result.common)?;
        for metric in result.scores.into_iter().flatten() {
            write!(out,"\t{:.12}",metric / result.common as f64)?;
        }
        writeln!(out)?;
    }
    Ok(())
}

pub(crate) fn run() -> Result<()> {
    reanalysis::watch_signals()?;
    let source = Teams::gen9ou_sets()?;
    let pools = [(4096,false),(4096,true),(65536,true)]
        .map(|(n,visible)| sets(&source,n,visible).map(|s| Pool::new(&s)));
    let [a,b,c] = pools;
    let pools = [a?,b?,c?];
    let mut buf = String::from("archive\tseed\trequests\tbase_six\tvisible_six\twide_six\tbase_truth\tvisible_truth\twide_truth\trescued\tcommon");
    for name in ["base","visible","wide","fit","systematic"] {
        write!(buf,"\t{name}_loss\t{name}_five\t{name}_hit")?;
    }
    writeln!(buf)?;
    for dataset in [V9,reanalysis::V10] { evaluate(&source,&pools,&dataset,&mut buf)?; }
    reanalysis::checkpoint();
    print!("{buf}");
    Ok(())
}

#[test]
fn systematic_variance_counts_only_the_fractional_part() {
    let p = [0.4,0.5,0.1];
    let [loss,sampled,hit] = metrics(&p,Some(2),true);
    assert!((loss-1.22).abs() < 1e-12);
    assert!((sampled-1.24).abs() < 1e-12);
    assert_eq!(hit,0.5);
    assert_eq!(metrics(&p,Some(0),true)[2],1.);
    assert_eq!(metrics(&p,None,true)[2],0.);
    assert!(metrics(&p,Some(2),false)[1] > sampled);
    assert_eq!(metrics(&[1.],Some(0),true),[0.,0.,1.]);
}

#[test]
fn catalog_joins_only_by_the_disclosed_species() {
    let src = Teams::gen9ou_sets().unwrap();
    let normal = sets(&src,4096,false).unwrap();
    let visible = sets(&src,4096,true).unwrap();
    assert_eq!(visible.values().map(Vec::len).sum::<usize>(),24576);
    let mut joined = 0;
    for (&id,entries) in &normal {
        let shown = details_species(id);
        if id!=shown {
            assert!(!visible.contains_key(&id));
            joined+=entries.len();
        }
        assert!(entries.iter().all(|s| visible[&shown].contains(s)));
    }
    assert!(joined>0);
}
