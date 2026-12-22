use super::{Donor,LegalActions,PlayerView,Pool,Result,Sampling,SpeciesId,Stream,WORLDS,bench,
    bench::name,rng_for,target};
use crate::{Action,distill::replies::switches::Threat,intervention::{estimate,lower_at}};
use std::collections::{BTreeMap,BTreeSet};

pub(super) const FIELDS:&str="visible\tpool\toriginal\tspread\ttarget\tfrequency\tprediction\tprior_brier\tmodel_brier\toriginal_distinct\tspread_distinct\ttarget_distinct";
pub(super) const FULL_FIELDS:&str="visible\tpool\toriginal\tfrequency_expansion\ttarget\tfrequency\tprediction\tprior_brier\tmodel_brier\toriginal_distinct\tfrequency_distinct\ttarget_distinct\toriginal_mass\tfrequency_mass\ttarget_mass\tactual_species";
const WEIGHTS:&str=include_str!("../../../evidence/pressure/destinations/model.txt");
const HEADER:&str="switch-target-1 36704b5d6565b3b251dbcd80045ac97d5f2a07b04b27ad5287eaa51e89de1f1e";
const SALT:u64=0x6e2d_09d1_0a55_b9af;
const ALTERNATIVES:usize=16;

#[derive(Clone,Copy)]
pub(super) struct Model([f64;10]);

impl Model {
    fn parse(text:&str) -> Option<Self> {
        let (tag,body)=text.strip_suffix('\n')?.split_once('\n')?;
        if tag!=HEADER { return None; }
        let mut fields=body.split(' ');
        let mut weights=[0.;10];
        for w in &mut weights {
            *w=fields.next()?.parse::<f64>().ok().filter(|n|n.is_finite())?;
        }
        fields.next().is_none().then_some(Self(weights))
    }

    pub(super) fn value(self, threat:Threat, id:SpeciesId) -> f64 {
        threat.features(id).iter().zip(self.0).map(|(x,w)|x*w).sum()
    }

    pub(super) fn frozen() -> Result<Self> {
        Self::parse(WEIGHTS).ok_or_else(||"invalid switch destination model".into())
    }
}

struct Candidate {
    donor:Donor,
    hidden:Vec<SpeciesId>,
}

pub(super) type Forecast=BTreeMap<SpeciesId,[f64;2]>;
type Group=[Vec<Candidate>;WORLDS];

fn forecast(groups:&Group, threat:Threat, model:Model) -> Option<Forecast> {
    let mut mass=Forecast::new();
    for candidate in groups.iter().flatten() {
        for &id in &candidate.hidden { mass.entry(id).or_default()[0]+=1.; }
    }
    let mut total=[0.;2];
    for (&id,p) in &mut mass {
        let value=model.value(threat,id);
        p[1]=p[0]*value.exp();
        for i in 0..2 { total[i]+=p[i]; }
    }
    for p in mass.values_mut() {
        for i in 0..2 {
            p[i]/=total[i];
            if !p[i].is_finite() || p[i]<=0. { return None; }
        }
    }
    Some(mass)
}

fn select(groups:&Group, target:Option<&Forecast>) -> [Donor;WORLDS] {
    let mut seen=BTreeSet::new();
    std::array::from_fn(|i| {
        let mut winner=&groups[i][0];
        let mut best=(0,0.);
        for candidate in &groups[i] {
            let mut score=(0,0.);
            for id in &candidate.hidden {
                if seen.contains(id) { continue; }
                score.0+=1;
                if let Some(p)=target { score.1+=p[id][1]; }
            }
            if score>best {
                best=score;
                winner=candidate;
            }
        }
        seen.extend(winner.hidden.iter().copied());
        winner.donor
    })
}

struct Plan {
    spread:[Donor;WORLDS],
    target:[Donor;WORLDS],
    mass:Forecast,
}

fn plan(pool:&Pool, sampling:&Sampling, threat:Threat, model:Model, seed:u64) -> Option<Plan> {
    if sampling.numbers.len()==6 {
        return Some(Plan {spread:sampling.original,target:sampling.original,mass:Forecast::new()});
    }
    let mut rng=rng_for(seed^SALT,Stream::Teams);
    let groups:Group=std::array::from_fn(|i| {
        let count=if i==0 { 1 } else { ALTERNATIVES };
        (0..count).map(|j| {
            let donor=if j==0 { sampling.original[i] } else {
                Donor {team:rng.sample(&sampling.tickets).0,start:rng.random(6) as usize}
            };
            let hidden=bench(&pool.teams[donor.team],&sampling.numbers,donor.start).map(|m|m.species).collect();
            Candidate {donor,hidden}
        }).collect()
    });
    if groups.iter().flatten().any(|c|c.hidden.len()+sampling.numbers.len()!=6) { return None; }
    let mass=forecast(&groups,threat,model)?;
    Some(Plan {spread:select(&groups,None),target:select(&groups,Some(&mass)),mass})
}

pub(super) struct Snapshot {
    known:Vec<String>,
    offered:BTreeMap<String,[usize;3]>,
    mass:Forecast,
}

#[derive(Clone,Copy)]
pub(super) enum Scope { Sample, Fit, Full(f64) }

pub(super) fn snapshot(pool:&Pool, v:&PlayerView<'_>, legal:&LegalActions, seed:u64,
                       model:Model, scope:Scope) -> Option<Snapshot> {
    let sampling=pool.sampling(v,&mut rng_for(seed,Stream::Teams))?;
    let threat=Threat::public(v)?;
    let known=v.foe_side().mons.iter().map(|m|name(m.species)).collect();
    let mut offered=BTreeMap::<String,[usize;3]>::new();
    let mut add=|i:usize,worlds:Vec<super::State>| {
        for state in worlds {
            for action in state.root_get_all_options().1 {
                if let Action::Switch(index)=action {
                    let species=state.side_two.pokemon.pkmn[index as usize].id.to_string();
                    offered.entry(species).or_default()[i]+=1;
                }
            }
        }
    };
    let mass=match scope {
        Scope::Sample=>{
            let chosen=plan(pool,&sampling,threat,model,seed)?;
            for (i,donors) in [&sampling.original,&chosen.spread,&chosen.target].into_iter().enumerate() {
                add(i,pool.project(v,legal,&sampling,donors)?);
            }
            chosen.mass
        }
        Scope::Fit=>target::forecast(pool,&sampling,threat,model,1.)?,
        Scope::Full(weight)=>{
            let mass=target::forecast(pool,&sampling,threat,model,weight)?;
            add(0,pool.project(v,legal,&sampling,&sampling.original)?);
            for column in 0..2 {
                let benches=target::expand(pool,&sampling,&mass,column,seed)?;
                add(1+column,pool.complete(v,legal,&sampling,benches)?);
            }
            mass
        }
    };
    Some(Snapshot {known,offered,mass})
}

pub(super) struct Observation {
    visible:bool,
    support:[usize;3],
    pool:usize,
    distinct:[usize;3],
    forecast:[f64;2],
    brier:[f64;2],
    energy:f64,
    covered:[f64;3],
}

impl Snapshot {
    pub(super) fn observe(self, label:&str) -> Result<Observation> {
        let visible=self.known.iter().any(|s|s==label);
        let support=self.offered.get(label).copied().unwrap_or_default();
        let distinct=std::array::from_fn(|i|self.offered.values().filter(|n|n[i]>0).count());
        if support.iter().any(|&n|n>WORLDS) { return Err("duplicate switch in one world".into()); }
        let mut forecast=[0.;2];
        let mut brier=[0.;2];
        let mut energy=0.;
        let mut covered=[0.;3];
        if !visible {
            brier=[1.;2];
            for (&id,row) in &self.mass {
                let species=name(id);
                energy+=(row[1]-row[0]).powi(2);
                if let Some(support)=self.offered.get(&species) {
                    for i in 0..3 { if support[i]>0 { covered[i]+=row[1]; } }
                }
                if species==label {
                    if forecast[0]>0. { return Err("ambiguous target label".into()); }
                    forecast=*row;
                }
                for i in 0..2 { brier[i]+=row[i]*row[i]; }
            }
            for i in 0..2 { brier[i]-=2.*forecast[i]; }
            if forecast[0]==0. && support.iter().any(|&n|n>0) {
                return Err("switch outside proposal pool".into());
            }
        }
        Ok(Observation {visible,support,pool:self.mass.len(),distinct,forecast,brier,energy,covered})
    }
}

impl Observation {
    pub(super) fn describe(&self,scope:Scope,actual:&str) -> String {
        let [a,b,c]=self.support;
        let [x,y,z]=self.distinct;
        let [p,q]=self.forecast;
        let [u,v]=self.brier;
        let mut row=format!("{}\t{}\t{a}\t{b}\t{c}\t{p}\t{q}\t{u}\t{v}\t{x}\t{y}\t{z}",usize::from(self.visible),self.pool);
        if matches!(scope,Scope::Full(_)) {
            let [a,b,c]=self.covered;
            row.push_str(&format!("\t{a}\t{b}\t{c}\t{actual}"));
        }
        row
    }
}

#[derive(Default)]
pub(super) struct Results {
    counts:[[usize;4];2],
    in_pool:usize,
    brier:[f64;2],
    deltas:[Vec<f64>;2],
    energy:f64,
    covered:[f64;3],
}

impl Results {
    pub(super) fn pair(&mut self, switches:&[Observation]) {
        let mut gains=[0.;2];
        let mut hidden=0;
        for obs in switches {
            let counts=&mut self.counts[usize::from(obs.visible)];
            counts[0]+=1;
            let offered=obs.support.map(|n|usize::from(n>0));
            for i in 0..3 { counts[i+1]+=offered[i]; }
            if !obs.visible {
                self.in_pool+=usize::from(obs.forecast[0]>0.);
                hidden+=1;
                self.energy+=obs.energy;
                for i in 0..3 { self.covered[i]+=obs.covered[i]; }
                for i in 0..2 {
                    self.brier[i]+=obs.brier[i];
                    gains[i]+=offered[2] as f64-offered[i] as f64;
                }
            }
        }
        for i in 0..2 { self.deltas[i].push(gains[i]/f64::from(hidden.max(1))); }
    }

    pub(super) fn calibrate(&self) -> Result<f64> {
        if self.counts[0][0]!=717 || self.counts[1][0]!=218 || self.energy<=0. {
            return Err("incomplete calibration switches".into());
        }
        let [p,q]=self.brier;
        let weight=((p-q+self.energy)/(2.*self.energy)).clamp(0.,1.);
        if !weight.is_finite() { return Err("invalid prior weight".into()); }
        eprintln!("fit hidden=717 prior_sum={p} raw_sum={q} energy={} weight={weight}",self.energy);
        Ok(weight)
    }

    pub(super) fn report(&self, label:&str, scope:Scope) -> bool {
        let [hidden,known]=self.counts;
        let n=hidden[0] as f64;
        eprintln!("{label} pairs={} hidden={hidden:?} known={known:?} in_pool={} frequency_brier={:.9} model_brier={:.9}",
            self.deltas[0].len(),self.in_pool,self.brier[0]/n,self.brier[1]/n);
        let mut pass=hidden[0]>0 && known[3]>=known[1] && self.brier[1]<self.brier[0];
        let comparison=if matches!(scope,Scope::Full(_)) {
            eprintln!("{label} hidden_mass={:?}",self.covered.map(|v|v/n));
            "frequency"
        } else { "spread" };
        for (control,gains) in ["original",comparison].into_iter().zip(&self.deltas) {
            let (mean,se)=estimate(gains);
            let lower=lower_at(gains,1600.);
            eprintln!("{label} vs={control} gain={mean:.8} se={se:.8} lower={lower:.8}");
            pass &= lower>0.;
        }
        pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::{generate,generator,opening,Root,SideId};

    #[test]
    fn only_new_species_count_and_priority_breaks_ties_after_diversity() {
        let donor=|team|Donor {team,start:0};
        let make=|team,hidden|Candidate {donor:donor(team),hidden};
        let [a,b,c,d,e]=[1,2,3,4,5].map(SpeciesId);
        let mut pool:Group=std::array::from_fn(|i|vec![make(i,vec![a,b])]);
        pool[1].push(make(5,vec![a,c]));
        pool[1].push(make(6,vec![a,d]));
        pool[2].push(make(7,vec![c,d]));
        pool[2].push(make(8,vec![c,e]));
        let mass=Forecast::from([(a,[0.,0.4]),(b,[0.,0.1]),(c,[0.,0.1]),(d,[0.,0.35]),(e,[0.,0.05])]);
        let spread=select(&pool,None);
        let targeted=select(&pool,Some(&mass));
        assert_eq!(spread[0],donor(0));
        assert_eq!(spread[1],donor(5));
        assert_eq!(targeted[1],donor(6));
        assert_eq!(targeted[2],donor(8));
        assert_eq!(targeted[4],donor(4));
    }

    #[test]
    fn private_moves_bench_and_chance_cannot_change_the_portfolio() {
        let source=generator().unwrap();
        let bank=Pool::build(&source,1024).unwrap();
        let own=generate(&source,540672000).unwrap();
        let foe=&bank.teams[0];
        let mut changed=foe.clone();
        changed.sets.swap(1,3);
        changed.sets[0].moves.swap(0,1);
        let model=Model::frozen().unwrap();
        for me in SideId::BOTH {
            let build=|team,seed| {
                let root=Root::capture(&opening(&own,team,me,seed).unwrap(),me).unwrap();
                let view=PlayerView::new(me,&root.tracker,&root.overlay);
                let sampling=bank.sampling(&view,&mut rng_for(4,Stream::Teams)).unwrap();
                let choices=plan(&bank,&sampling,Threat::public(&view).unwrap(),model,4).unwrap();
                assert_eq!(choices.target[0],sampling.original[0]);
                for i in 0..2 {
                    assert!((choices.mass.values().map(|p|p[i]).sum::<f64>()-1.).abs()<1e-9);
                }
                let original=bank.project(&view,&root.menu,&sampling,&sampling.original).unwrap();
                let mut result=Vec::new();
                for donors in [&choices.spread,&choices.target] {
                    let worlds=bank.project(&view,&root.menu,&sampling,donors).unwrap();
                    for (i,state) in worlds.into_iter().enumerate() {
                        let mut restored=state.clone();
                        for j in sampling.numbers.len()..6 {
                            restored.side_two.pokemon.pkmn[j]=original[i].side_two.pokemon.pkmn[j].clone();
                        }
                        restored.set_conditional_mechanics();
                        assert_eq!(restored.serialize(),original[i].serialize());
                        result.push(state.serialize());
                    }
                }
                (choices.mass,result)
            };
            assert_eq!(build(foe,17),build(&changed,29));
        }
    }

    #[test]
    fn fit_minimizes_brier_over_the_whole_forecast_and_clamps_at_the_endpoints() {
        let mut sample=Results::default();
        assert!(sample.calibrate().is_err());
        sample.counts[1][0]=218;
        for i in 0..717 {
            let menu=Snapshot {known:vec![],offered:BTreeMap::new(),
                mass:BTreeMap::from([(SpeciesId(1),[0.5,0.75]),(SpeciesId(2),[0.5,0.25])])};
            let id=SpeciesId(if i<430 { 1 } else { 2 });
            sample.pair(&[menu.observe(&name(id)).unwrap()]);
        }
        let expected=(430./717.-0.5)/0.25;
        assert!((sample.calibrate().unwrap()-expected).abs()<1e-12);
        sample.brier=[0.,1000.];
        assert_eq!(sample.calibrate().unwrap(),0.);
        sample.brier=[1000.,0.];
        assert_eq!(sample.calibrate().unwrap(),1.);
    }

    #[test]
    fn score_unrepresented_targets_and_include_draws_without_a_switch() {
        assert!(Model::parse(&WEIGHTS.replace(HEADER,"unregistered")).is_none());
        assert!(Model::parse(&format!("{WEIGHTS}0\n")).is_none());
        assert!(Model::parse(&format!("{HEADER}\nNaN 0 0 0 0 0 0 0 0 0\n")).is_none());
        let obs=Snapshot {known:vec![],offered:BTreeMap::new(),
            mass:BTreeMap::from([(SpeciesId(1),[0.5,0.75]),(SpeciesId(2),[0.5,0.25])])}.observe("MISSING").unwrap();
        assert_eq!(obs.brier,[1.5,1.625]);
        let mut panel=Results::default();
        panel.pair(&[obs]);
        panel.pair(&[]);
        assert_eq!(panel.counts,[[1,0,0,0],[0;4]]);
        assert_eq!(panel.deltas[0],[0.,0.]);
        assert!(!panel.report("missing",Scope::Sample));
    }
}
