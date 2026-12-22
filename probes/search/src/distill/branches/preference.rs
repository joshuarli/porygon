use super::{Agent,Choice,Fnv1a,LegalActions,Path,PlayerView,Result,fit,format_choice,fs,
            generation,hex,review,rng_for,stream};
use crate::{arena::arbiter::pair::candidates,intervention::{estimate,lower_at}};
use porygon::student::{Example,Student};
use std::io::{BufWriter,Write};

const NAMES: [&str;3] = ["linear","nonlinear","agree"];

fn target(scores: [f64;2]) -> Result<(usize,usize)> {
    if !scores.iter().all(|&x|x==0. || x==0.5 || x==1.) { return Err("invalid terminal score".into()); }
    let gain=scores[1]-scores[0];
    Ok((usize::from(gain>0.),(2.*gain.abs()) as usize))
}

fn train(parents:&Path, traces:&Path, dir:&Path) -> Result<[Student;2]> {
    let mut samples=[Vec::new(),Vec::new()];
    let mut ledger=BufWriter::new(fs::File::create_new(dir.join("training.tsv"))?);
    let mut hash=Fnv1a::new();
    for code in [include_bytes!("preference.rs").as_slice(),include_bytes!("../branches.rs"),
                 include_bytes!("../../../../../crates/porygon/src/student.rs")] {
        hash.write(code);
    }
    let mut offered=0;
    let mut retained=0;
    writeln!(ledger,"seed\tseat\trequest\tfirst\tsecond\tfirst_score\tsecond_score\tcopies")?;
    review("train",parents,traces,|seed,n,v,legal,pair,scores| {
        let mask=candidates(legal,pair[0],pair[1]).ok_or("illegal training pair")?;
        let (index,weight)=target(scores)?;
        offered+=weight;
        let mut copies=0;
        if weight>0 && Example::new(v,&mask,pair[index]).is_some() {
            copies=weight;
            retained+=weight;
            for training in &mut samples {
                for _ in 0..copies {
                    training.push(Example::new(v,&mask,pair[index]).ok_or("encoding changed")?);
                }
            }
        }
        let line=format!("{seed}\t{:?}\t{n}\t{}\t{}\t{}\t{}\t{copies}\n",v.me,
            format_choice(&pair[0],1),format_choice(&pair[1],1),scores[0],scores[1]);
        hash.write(line.as_bytes());
        ledger.write_all(line.as_bytes())?;
        Ok(())
    })?;
    ledger.flush()?;
    if offered==0 || retained*10<offered*9 { return Err("insufficient decisive training coverage".into()); }
    println!("training={} available_half_points={retained}/{offered}",hex(&hash.digest()));
    let fit=|i:usize,training:&mut [Example]| -> Result<Student> {
        let model=Student::fit(training,i!=0,hash.digest())?;
        fs::write(dir.join(format!("{}.txt",NAMES[i])),&model)?;
        Ok(Student::decode(&model)?)
    };
    Ok([fit(0,&mut samples[0])?,fit(1,&mut samples[1])?])
}

fn prefer(v:&PlayerView<'_>, legal:&LegalActions, pair:[Choice;2], judges:&[Student;2]) -> Result<Option<[bool;2]>> {
    let mask=candidates(legal,pair[0],pair[1]).ok_or("illegal comparison")?;
    if Example::new(v,&mask,pair[0]).is_none() { return Ok(None); }
    let reverse=candidates(legal,pair[1],pair[0]).ok_or("illegal reverse comparison")?;
    let mut result=[false;2];
    for (take,judge) in result.iter_mut().zip(judges) {
        let select=|menu:&LegalActions|judge.decide(v,menu,&mut rng_for(0,stream(v.me)))
            .filter(|a|pair.contains(a)).ok_or("unranked alternative");
        *take=select(&mask)?==pair[1] && select(&reverse)?==pair[1];
    }
    Ok(Some(result))
}

#[derive(Clone,Copy)]
struct Test {
    encoded: bool,
    changed: [bool;3],
    gain: f64,
}

impl Test {
    fn new(scores:[f64;2], take:Option<[bool;2]>) -> Self {
        let [a,b]=take.unwrap_or_default();
        Self {encoded:take.is_some(),changed:[a,b,a && b],gain:scores[1]-scores[0]}
    }
}

#[derive(Default)]
struct Contrast {
    changes: usize,
    better: usize,
    worse: usize,
    gains: Vec<f64>,
}

impl Contrast {
    fn push(&mut self, both:&[Option<Test>;2], i:usize) {
        let mut delta=0.;
        for row in both.iter().flatten().filter(|r|r.changed[i]) {
            self.changes+=1;
            self.better+=usize::from(row.gain>0.);
            self.worse+=usize::from(row.gain<0.);
            delta+=row.gain/2.;
        }
        self.gains.push(delta);
    }
}

fn test(parents:&Path, traces:&Path, judges:&[Student;2], dir:&Path) -> Result<()> {
    let split=generation::seeds("test")?;
    let mut results=vec![[None;2];(split.end-split.start) as usize];
    let mut out=BufWriter::new(fs::File::create_new(dir.join("diagnostic.tsv"))?);
    writeln!(out,"seed\tseat\trequest\tfirst\tsecond\tdelta\tencoded\tlinear\tnonlinear\tagree")?;
    review("test",parents,traces,|seed,n,v,legal,pair,scores| {
        let row=Test::new(scores,prefer(v,legal,pair,judges)?);
        if results[(seed-split.start) as usize][v.me.index()].replace(row).is_some() {
            return Err("duplicate preference".into());
        }
        let [a,b,c]=row.changed;
        writeln!(out,"{seed}\t{:?}\t{n}\t{}\t{}\t{}\t{}\t{a}\t{b}\t{c}",v.me,
            format_choice(&pair[0],1),format_choice(&pair[1],1),row.gain,row.encoded)?;
        Ok(())
    })?;
    out.flush()?;
    let rows=results.iter().flatten().flatten();
    let offered=rows.clone().count();
    let encoded=rows.filter(|r|r.encoded).count();
    println!("diagnostic draws={} encoded={encoded}/{offered}",results.len());
    for (i,label) in NAMES.iter().enumerate() {
        let mut comparison=Contrast::default();
        for game in &results { comparison.push(game,i); }
        let Contrast {changes,better,worse,gains}=comparison;
        let (mean,se)=estimate(&gains);
        let lower=lower_at(&gains,600.);
        let eligible=10*encoded>=9*offered && changes>=64 && lower>0.;
        println!("{label} changes={changes} better={better} worse={worse} gain={mean:.8} se={se:.8} lower={lower:.8} eligible={eligible}");
    }
    Ok(())
}

pub(super) fn run(train_path:&Path, a:&Path, test_path:&Path, b:&Path, dir:&Path) -> Result<()> {
    fit::publish(dir,|dir| {
        let judges=train(train_path,a,dir)?;
        test(test_path,b,&judges,dir)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_observed_regret_sets_the_label_and_weight() {
        for x in [0.,0.5,1.] { assert_eq!(target([x,x]).unwrap().1,0); }
        for (a,b,n) in [(0.,0.5,1),(0.5,1.,1),(0.,1.,2)] {
            assert_eq!(target([a,b]).unwrap(),(1,n));
            assert_eq!(target([b,a]).unwrap(),(0,n));
        }
        for x in [0.1,-1.,f64::NAN] { assert!(target([0.,x]).is_err()); }
    }

    #[test]
    fn unencoded_rows_and_missing_seats_dilute_the_gain() {
        let a=Test::new([0.,1.],Some([true,false]));
        let b=Test::new([1.,0.5],Some([true,true]));
        let c=Test::new([0.,1.],None);
        let mut scores=Contrast::default();
        for pair in [[Some(a),Some(b)],[Some(c),None],[None,None]] { scores.push(&pair,0); }
        assert_eq!(scores.gains,[0.25,0.,0.]);
        assert_eq!((scores.better,scores.worse,scores.changes),(1,1,2));
        let mut agree=Contrast::default();
        agree.push(&[Some(a),Some(b)],2);
        assert_eq!(agree.gains,[-0.25]);
    }
}
