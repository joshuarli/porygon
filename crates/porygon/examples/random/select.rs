use super::{prior::Result, rollout::{MIN_GAIN, Plan, choose}};
use pikapro::Choice;
use pikapro_protocol::format_choice;
use porygon::{contract::Fnv1a, shard::hex};
use std::io::{self, Read};

const RECEIPT: &str = "d7cbb2c1d983678a65d9a605178bf90ce091e65ea2424dd4f8135c70aefe47ff";
const WIDTH: usize = 16;
type Features = [f64;WIDTH];

struct Offers<'a> {
    menu: &'a [&'a str],
    base: usize,
    proposals: &'a [usize],
    scores: &'a [Vec<u8>],
}

impl Offers<'_> {
    fn features(&self, action: usize) -> Features {
        let base = self.menu[self.base];
        let alt = self.menu[action];
        let switch = |s: &str| f64::from(s.starts_with("switch "));
        let tera = |s: &str| f64::from(s.ends_with(" terastallize"));
        let same = base.trim_end_matches(" terastallize") == alt.trim_end_matches(" terastallize");
        let score = |i: usize, j: usize| f64::from(self.scores[i][j])/16.;
        let x = score(0,action)-score(0,self.base);
        let y = score(1,action)-score(1,self.base);
        let z = score(2,action)-score(2,self.base);
        let voted = |i: usize| f64::from(self.proposals[i]==action);
        [1., x, y, z, x.min(y), x*y, score(0,self.base)-0.5, score(1,self.base)-0.5,
         voted(0), voted(1), voted(2), switch(base), switch(alt), tera(base), tera(alt), f64::from(same)]
    }

    fn pick(&self, model: &Model) -> usize {
        let mut chosen = self.base;
        let mut best = 0.;
        for &action in self.proposals {
            if action == self.base { continue; }
            let x = self.features(action);
            let [a,b] = model.slopes.map(|w| dot(&x,&w));
            let robust = (a+b+2.*a.min(b))/4.;
            if robust>best {
                chosen = action;
                best = robust;
            }
        }
        chosen
    }
}

fn dot(a: &Features, b: &Features) -> f64 {
    a.iter().zip(b).map(|(x,y)| x*y).sum()
}

#[derive(Default)]
struct Fit {
    gram: [Features;WIDTH],
    rhs: Features,
    examples: usize,
}

impl Fit {
    fn add(&mut self, x: Features, gain: f64) {
        self.examples += 1;
        for (i,&xi) in x.iter().enumerate() {
            self.rhs[i] += xi*gain;
            for (entry,&xj) in self.gram[i].iter_mut().zip(&x) { *entry += xi*xj; }
        }
    }

    fn solve(self) -> Result<Features> {
        if self.examples==0 { return Err("no action contrasts".into()); }
        let mut w = [0.;WIDTH];
        for _ in 0..512 {
            let mut change = 0f64;
            for i in 0..WIDTH {
                let penalty = if i==0 { 0. } else { 64. };
                let residual = self.rhs[i]-dot(&self.gram[i],&w)-penalty*w[i];
                let step = residual/(self.gram[i][i]+penalty);
                change = change.max(step.abs());
                w[i] += step;
            }
            if change < 1e-10 && w.iter().all(|v| v.is_finite()) { return Ok(w); }
        }
        Err("reply regression did not converge".into())
    }
}

fn number(s: &str) -> Result<usize> {
    s.parse().map_err(|_| format!("bad index or score {s}"))
}

fn observation(line: &str, fit: &mut Fit) -> Result<()> {
    let fields: Vec<_> = line.split('\t').collect();
    if fields.len()!=27 { return Err("unexpected responses schema".into()); }
    let menu: Vec<_> = fields[3].split(',').collect();
    let choices = fields[8..12].iter().map(|s| number(s)).collect::<Result<Vec<_>>>()?;
    let labels = fields[19..23].iter().map(|s| number(s)).collect::<Result<Vec<_>>>()?;
    if choices.iter().any(|&i| i>=menu.len()) || labels.iter().any(|&x| x>2) {
        return Err("invalid choice or terminal score".into());
    }
    if number(fields[15])?==0 {
        if choices.iter().any(|&i| i!=choices[0]) || labels.iter().any(|&x| x!=labels[0]) {
            return Err("missing support changed the outcome".into());
        }
        return Ok(());
    }
    let scores = fields[12..15].iter().map(|text| {
        let values = text.split(',').map(|s| s.parse::<u8>().map_err(|_| "bad score".to_string()))
            .collect::<Result<Vec<_>>>()?;
        if values.len()!=menu.len() || values.iter().any(|&v| v>16) {
            return Err("invalid response slate".into());
        }
        Ok(values)
    }).collect::<Result<Vec<_>>>()?;
    let offers = Offers { menu: &menu, base: choices[0], proposals: &choices[1..], scores: &scores };
    for i in 1..4 {
        let action = choices[i];
        if action != choose(&scores[i-1],choices[0],MIN_GAIN) {
            return Err("unexpected proposal".into());
        }
        if let Some(j) = choices[..i].iter().position(|&v| v==action) {
            if labels[j] != labels[i] { return Err("inconsistent duplicate action labels".into()); }
            continue;
        }
        fit.add(offers.features(action),(labels[i] as f64-labels[0] as f64)/2.);
    }
    Ok(())
}

pub(super) struct Model {
    pub(super) slopes: [Features;2],
}

impl Model {
    pub(super) fn train() -> Result<Self> {
        let mut data = String::new();
        io::stdin().take(16*1024*1024).read_to_string(&mut data).map_err(|e| e.to_string())?;
        Self::fit(&data)
    }

    fn fit(data: &str) -> Result<Self> {
        let mut id = Fnv1a::new();
        id.write(data.as_bytes());
        if hex(&id.digest())!=RECEIPT { return Err("expected the archived responses.tsv".into()); }
        let mut fits = [Fit::default(),Fit::default()];
        let mut rows = data.lines().skip(1);
        for fit in &mut fits {
            for _ in 0..16384 {
                observation(rows.next().ok_or("short training data")?,fit)?;
            }
        }
        if rows.next().is_some() { return Err("extra training row".into()); }
        let [simple,mirror] = fits;
        eprintln!("responses={RECEIPT} simple={} mirror={}",simple.examples,mirror.examples);
        let slopes = [simple.solve()?,mirror.solve()?];
        eprintln!("coefficients={slopes:?}");
        Ok(Self { slopes })
    }

    pub(super) fn extend(&self, plan: &mut Plan) {
        let strings: Vec<_> = plan.menu.iter().map(|&a| format_choice(&Choice::single(a),1)).collect();
        let menu = strings.iter().map(String::as_str).collect::<Vec<_>>();
        let offers = Offers { menu: &menu, base: plan.base, proposals: &plan.selected, scores: &plan.scores };
        let learned = offers.pick(self);
        let pooled: Vec<_> = plan.scores[0].iter().zip(&plan.scores[1]).map(|(x,y)| x+y).collect();
        let control = choose(&pooled,plan.base,2*MIN_GAIN);
        plan.selected.extend([control,learned]);
    }
}

#[test]
fn repeated_proposals_contribute_one_contrast() {
    let row = |y| format!("r\t0\tP2\tmove 1,switch 3\t8\t6\t8\t8\t0\t1\t1\t0\t2,8\t2,6\t4,4\t32\t0\t0\t0\t0\t2\t{y}\t0\t0\t0\t0\td");
    let mut fit = Fit::default();
    observation(&row(2),&mut fit).unwrap();
    assert_eq!(fit.examples,1);
    assert_eq!(fit.rhs[0],1.);
    assert_eq!(fit.rhs[12],1.);
    assert!(observation(&row(0),&mut Fit::default()).is_err());
    assert!(observation(&row(2).replace("4,4","4,5,5"),&mut Fit::default()).is_err());
    assert!(Model::fit(&row(2)).is_err());
}

#[test]
fn ridge_shrinks_nonconstant_features_and_keeps_the_intercept() {
    let mut fit = Fit::default();
    for sign in [-1.,1.] {
        let mut x = [0.;WIDTH];
        x[0] = 1.;
        x[1] = sign;
        fit.add(x,0.5+0.5*sign);
    }
    let w = fit.solve().unwrap();
    assert_eq!(w[0],0.5);
    assert_eq!(w[1],1./66.);
    assert_eq!(w[2..],[0.;WIDTH-2]);
    assert!(Fit::default().solve().is_err());
}

#[test]
fn agreement_can_beat_one_large_partisan_gain() {
    let scores = [vec![0,16,6],vec![0,0,6],vec![0,0,6]];
    let offers = Offers { menu: &["move 1","move 1 terastallize","switch 6"], base: 0,
                          proposals: &[1,2,2], scores: &scores };
    let mut model = Model { slopes: [[0.;WIDTH];2] };
    assert_eq!(offers.pick(&model),0);
    model.slopes[0][1] = 1.;
    model.slopes[1][2] = 1.;
    assert_eq!(offers.pick(&model),2);
    model.slopes[0][0] = -1.;
    assert_eq!(offers.pick(&model),0);
}

#[test]
#[ignore = "reads the archived, decompressed responses TSV from RESPONSES"]
fn frozen_labels_fit_both_models() {
    let path = std::env::var("RESPONSES").unwrap();
    let data = std::fs::read_to_string(path).unwrap();
    let model = Model::fit(&data).unwrap();
    assert_ne!(model.slopes[0],model.slopes[1]);
    assert!(Model::fit(&data[1..]).is_err());
}
