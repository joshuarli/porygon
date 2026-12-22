use super::{FOLLOW,Fnv1a,Match,Panel,Result,contest::Window,fit,hex,schedule::TUNING};
use std::{fmt::Write,fs,path::Path};

const FACTORS: [&str;4] = ["tera","switch","concentration","vote"];
const GROUPS: usize = 8;

#[derive(Clone,Copy,Debug)]
pub(super) struct Corner(u8);

impl Corner {
    fn new(mask: u8) -> Result<Self> {
        if mask>=16 { return Err("expected mask 0 through 15".into()); }
        Ok(Self(mask))
    }

    fn opposite(self) -> Self { Self(15-self.0) }

    pub(super) fn settings(self) -> [f64;4] {
        std::array::from_fn(|i| if self.0 & (1<<i)==0 { -1. } else { 1. })
    }

    pub(super) fn window(self, name: &str) -> Option<(u64,usize)> {
        let &(_,first,n)=TUNING.iter().find(|t| t.0==name)?;
        if n==0 || !n.is_multiple_of(GROUPS) { return None; }
        let group=usize::from(self.0.min(self.opposite().0));
        Some((first+(group*(n/GROUPS)) as u64,n/GROUPS))
    }

    fn read(self, stage: &str, root: &Path, id: &mut Fnv1a) -> Result<Window> {
        let mask=format!("{:02}",self.0);
        let fixture=Match::new(Panel::Tuning(self))?;
        let (window,digest)=Window::evaluate(fixture,&mask,FOLLOW,stage,&root.join(&mask))?;
        id.write(&[self.0]);
        id.write(digest.as_bytes());
        Ok(window)
    }
}

fn contrast(positive: &[f64], negative: &[f64]) -> Result<(f64,f64)> {
    let n=positive.len() as f64;
    if n<2. || positive.len()!=negative.len() { return Err("unpaired policy shifts".into()); }
    let mut total=0.;
    let mut squares=0.;
    for (&a,&b) in positive.iter().zip(negative) {
        let d=(a-b)/2.;
        total+=d;
        squares+=d*d;
    }
    let mean=total/n;
    Ok((mean,((squares-total*mean)/(n*(n-1.))).max(0.)))
}

#[derive(Default)]
struct Effects {
    deltas: [f64;4],
    variance: f64,
}

impl Effects {
    fn add(&mut self, corner: Corner, a: &[f64], b: &[f64]) -> Result<()> {
        let (d,v)=contrast(a,b)?;
        let n=GROUPS as f64;
        for (delta,sign) in self.deltas.iter_mut().zip(corner.settings()) {
            *delta+=sign*d/n;
        }
        self.variance+=v/(n*n);
        Ok(())
    }
}

fn update(played: [f64;4], adjudicated: [f64;4]) -> [f64;4] {
    let gradient: [f64;4] = std::array::from_fn(|i|(played[i]+adjudicated[i])/2.);
    let scale=gradient.iter().fold(0.02_f64,|max,x|max.max(x.abs()));
    gradient.map(|x|x/scale)
}

fn verify(root: &Path, destination: Option<&Path>) -> Result<()> {
    let stage=if destination.is_some() { "train" } else { "smoke" };
    let mut id=Fnv1a::new();
    id.write(include_bytes!("tuning.rs"));
    let mut valid=true;
    let mut played=Effects::default();
    let mut adjudicated=Effects::default();
    for i in 0..GROUPS {
        let corner=Corner::new(i as u8)?;
        let a=corner.read(stage,root,&mut id)?;
        let b=corner.opposite().read(stage,root,&mut id)?;
        valid &= a.valid() && b.valid();
        if destination.is_some() {
            played.add(corner,&a.played,&b.played)?;
            adjudicated.add(corner,&a.adjudicated,&b.adjudicated)?;
            for (action,w) in [(corner,a),(corner.opposite(),b)] {
                let score=|x:&[f64]| (1.+x.iter().sum::<f64>()/x.len() as f64)/2.;
                println!("mask={:02} terminal={:.8} adjudicated={:.8}",action.0,score(&w.played),score(&w.adjudicated));
            }
        }
    }
    let Some(dir)=destination else { return Ok(()); };
    if !valid { return Err("unmatched spending or unreliable training policy".into()); }
    let next=update(played.deltas,adjudicated.deltas);
    let mut effects=String::from("coordinate\tterminal\tse\tadjudicated\tadjudicated_se\tupdate\n");
    for (i,label) in FACTORS.iter().enumerate() {
        writeln!(effects,"{label}\t{}\t{}\t{}\t{}\t{}",played.deltas[i],played.variance.sqrt(),
            adjudicated.deltas[i],adjudicated.variance.sqrt(),next[i])?;
    }
    let [t,s,c,v]=next;
    let model=format!("reply-shift-1 {}\n{t} {s} {c} {v}\n",hex(&id.digest()));
    fs::write(dir.join("effects.tsv"),effects)?;
    fs::write(dir.join("model.txt"),model)?;
    Ok(())
}

pub(super) fn run(args: &[String]) -> Result<()> {
    match args {
        [cmd,stage,mask,block] if cmd=="play" => {
            let corner=Corner::new(mask.parse()?)?;
            Match::new(Panel::Tuning(corner))?.collect(stage,block.parse()?)
        }
        [cmd,root] if cmd=="verify" => verify(Path::new(root),None),
        [cmd,root,dir] if cmd=="fit" => fit::publish(Path::new(dir),|new|verify(Path::new(root),Some(new))),
        _ => Err(super::super::HELP.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_draw_has_exactly_two_opposite_settings_with_matching_seats() {
        assert!(Corner::new(16).is_err());
        for (name,first,n) in TUNING {
            let mut visits=vec![Vec::new();n];
            for mask in 0..16 {
                let corner=Corner::new(mask).unwrap();
                let (seed,count)=corner.window(name).unwrap();
                let panel=Panel::Tuning(corner);
                let blocks=count.div_ceil(super::super::SIZE);
                assert!(panel.block_range(name,blocks).is_none());
                for block in 0..blocks {
                    for key in panel.block_range(name,block).unwrap() {
                        assert!((seed..seed+count as u64).contains(&key));
                        visits[(key-first) as usize].push(corner.settings());
                    }
                }
            }
            for pair in visits {
                assert_eq!(pair.len(),2);
                assert_eq!(pair[0],pair[1].map(|x|-x));
            }
        }
    }

    #[test]
    fn recover_the_correct_direction_from_paired_terminal_returns() {
        for factor in 0..4 {
            let mut effects=Effects::default();
            for i in 0..GROUPS {
                let c=Corner::new(i as u8).unwrap();
                let sign=c.settings()[factor];
                effects.add(c,&[sign,sign,0.,0.],&[-sign,-sign,0.,0.]).unwrap();
            }
            let mut expected=[0.;4];
            expected[factor]=0.5;
            assert_eq!(effects.deltas,expected);
            assert!((effects.variance-1./96.).abs()<1e-10);
        }
        assert_eq!(update([0.01;4],[0.;4]),[0.25;4]);
        assert_eq!(update([0.5,-1.,0.5,0.],[0.5,-1.,-0.5,0.]),[0.5,-1.,0.,0.]);
        assert!(contrast(&[1.,1.],&[1.]).is_err());
    }
}
