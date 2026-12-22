use super::{Pool,Sampling,SpeciesId,Stream,WORLDS,bench,hypotheses::{Forecast,Model},number,rng_for};
use crate::{Format,PokemonSet,distill::replies::switches::Threat};
use pikapro::data::{Effectiveness,Type};

const SALT:u64=0x31ec_d215_75cb_4f19;

pub(super) struct Species {
    id:SpeciesId,
    tickets:u32,
}

pub(super) fn catalogue(pool:&Pool) -> Vec<Species> {
    let mut entries=pool.members.iter().map(|(&id,rows)|Species {
        id,tickets:rows.iter().filter(|(_,slot)|*slot!=0).count() as u32,
    }).collect::<Vec<_>>();
    entries.sort_unstable_by_key(|s|s.id);
    entries
}

pub(super) fn forecast(pool:&Pool, sampling:&Sampling, threat:Threat, model:Model, weight:f64) -> Option<Forecast> {
    let mut mass=Forecast::new();
    if sampling.numbers.len()==6 { return Some(mass); }
    let mut total=[0.;2];
    for entry in &pool.candidates {
        if sampling.numbers.contains(&number(entry.id)) { continue; }
        let count=f64::from(entry.tickets).max(0.5);
        let p=[count,count*model.value(threat,entry.id).exp()];
        for i in 0..2 { total[i]+=p[i]; }
        mass.insert(entry.id,p);
    }
    if mass.is_empty() { return None; }
    for p in mass.values_mut() {
        p[0]/=total[0];
        p[1]=(1.-weight)*p[0]+weight*(p[1]/total[1]);
        if p.iter().any(|&x|!x.is_finite() || x<=0.) { return None; }
    }
    Some(mass)
}

#[derive(Clone,Default)]
struct Limits {
    numbers:Vec<i16>,
    types:[u8;Type::COUNT],
    weak:[u8;Type::COUNT],
    double:u32,
    freeze:u8,
    maximum:bool,
}

impl Limits {
    fn add(&mut self, set:&PokemonSet) -> bool {
        let data=Format::gen9_random_battle().dex.species(set.species);
        if self.numbers.contains(&data.num) || (set.level==100 && self.maximum) { return false; }
        self.numbers.push(data.num);
        self.maximum|=set.level==100;
        for ty in [Some(data.types.primary),data.types.secondary].into_iter().flatten() {
            self.types[ty as usize]+=1;
            if self.types[ty as usize]>2 { return false; }
        }
        for (i,attack) in Type::ALL.into_iter().enumerate() {
            let value=|ty|match attack.against(ty) {
                Effectiveness::Exp(e)=>e,
                Effectiveness::Immune=>0,
            };
            let n=value(data.types.primary)+data.types.secondary.map_or(0,value);
            if n>0 {
                self.weak[i]+=1;
                if self.weak[i]>3 { return false; }
            }
            if n>1 {
                if self.double & (1<<i)!=0 { return false; }
                self.double|=1<<i;
            }
            if attack==Type::Ice && (n>0 || n> -2 && data.types.contains(Type::Water)) {
                self.freeze+=1;
                if self.freeze>4 { return false; }
            }
        }
        true
    }
}

pub(super) fn expand<'a>(pool:&'a Pool, sampling:&'a Sampling, mass:&Forecast, column:usize,
                         seed:u64) -> Option<[Vec<&'a PokemonSet>;WORLDS]> {
    let mut worlds=sampling.original.map(|d|bench(&pool.teams[d.team],&sampling.numbers,d.start).collect::<Vec<_>>());
    if mass.is_empty() { return Some(worlds); }
    let mut ranked=pool.candidates.iter().filter(|s|s.tickets>0).filter_map(|entry| {
        Some((entry,mass.get(&entry.id)?[column]))
    }).collect::<Vec<_>>();
    ranked.sort_by(|a,b|b.1.total_cmp(&a.1));
    let mut rng=rng_for(seed^SALT,Stream::Teams);
    for world in 1..WORLDS {
        let mut visible=Limits::default();
        if !sampling.visible[world].iter().all(|&(i,j)|visible.add(&pool.teams[i].sets[j])) { continue; }
        let mut loss=f64::INFINITY;
        let mut removal=None;
        for (k,set) in worlds[world].iter().enumerate() {
            let duplicate=worlds.iter().flatten().filter(|m|m.species==set.species).count()>1;
            let cost=if duplicate { 0. } else { mass.get(&set.species)?[column] };
            if cost>=loss { continue; }
            let mut limits=visible.clone();
            if worlds[world].iter().enumerate().all(|(j,m)|k==j || limits.add(m)) {
                loss=cost;
                removal=Some((k,limits));
            }
        }
        let Some((k,limits))=removal else { continue; };
        for &(entry,p) in &ranked {
            if p<=loss { break; }
            if worlds.iter().flatten().any(|m|m.species==entry.id) { continue; }
            let n=rng.random(entry.tickets) as usize;
            let &(i,j)=pool.members.get(&entry.id)?.iter().filter(|(_,j)|*j!=0).nth(n)?;
            let replacement=&pool.teams[i].sets[j];
            if limits.clone().add(replacement) {
                worlds[world][k]=replacement;
                break;
            }
        }
    }
    Some(worlds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PlayerView,random::{Root,SideId,generate,generator,opening}};
    use std::collections::BTreeSet;

    #[test]
    fn composition_checks_keep_generated_benches_and_reject_duplicate_species_or_levels() {
        let source=generator().unwrap();
        for seed in 0..256 {
            let team=generate(&source,seed).unwrap();
            let mut limits=Limits::default();
            assert!(team.sets.iter().all(|s|limits.add(s)),"team {seed}");
            let mut limits=Limits::default();
            assert!(limits.add(&team.sets[0]));
            assert!(!limits.add(&team.sets[0]));
            let mut pair=team.sets[..2].to_vec();
            let mut limits=Limits::default();
            pair[0].level=100;
            pair[1].level=100;
            assert!(limits.add(&pair[0]));
            assert!(!limits.add(&pair[1]));
        }
    }

    #[test]
    fn rusted_sword_changes_the_generated_species_before_the_first_switch_request() {
        let source=generator().unwrap();
        for (draw,me) in [(963379236,SideId::P1),(963379269,SideId::P2)] {
            let ours=generate(&source,2*draw+me.index() as u64).unwrap();
            let foe=generate(&source,2*draw+me.foe().index() as u64).unwrap();
            let name=super::super::bench::name;
            let slot=ours.sets.iter().position(|s|name(s.species)=="ZACIAN").unwrap();
            let item=ours.sets[slot].item.unwrap();
            assert_eq!(Format::gen9_random_battle().dex.item(item).name,"Rusted Sword");
            let root=Root::capture(&opening(&ours,&foe,me,draw).unwrap(),me).unwrap();
            assert_eq!(name(root.overlay.mons[slot].species),"ZACIANCROWNED");
        }
    }

    #[test]
    fn full_prior_changes_one_hidden_slot_only_for_more_covered_probability() {
        let source=generator().unwrap();
        let pool=Pool::build(&source,1024).unwrap();
        let own=generate(&source,540672000).unwrap();
        let team=&pool.teams[0];
        let mut alternate=team.clone();
        alternate.sets[0].moves.swap(0,1);
        alternate.sets.swap(2,4);
        let model=Model::frozen().unwrap();
        for me in SideId::BOTH {
            let replay=|foe,draw| {
                let root=Root::capture(&opening(&own,foe,me,draw).unwrap(),me).unwrap();
                let view=PlayerView::new(me,&root.tracker,&root.overlay);
                let sampling=pool.sampling(&view,&mut rng_for(4,Stream::Teams)).unwrap();
                let threat=Threat::public(&view).unwrap();
                let mass=forecast(&pool,&sampling,threat,model,0.4).unwrap();
                let raw=forecast(&pool,&sampling,threat,model,1.).unwrap();
                assert!(mass.len()>100);
                for (&id,p) in &mass {
                    assert!(!sampling.numbers.contains(&number(id)));
                    assert!((p[1]-0.6*p[0]-0.4*raw[&id][1]).abs()<1e-12);
                }
                let baseline=pool.project(&view,&root.menu,&sampling,&sampling.original).unwrap();
                let initial=sampling.original.map(|d|bench(&pool.teams[d.team],&sampling.numbers,d.start).collect::<Vec<_>>());
                let mut serialized=Vec::new();
                for column in 0..2 {
                    assert!((mass.values().map(|p|p[column]).sum::<f64>()-1.).abs()<1e-10);
                    let edited=expand(&pool,&sampling,&mass,column,4).unwrap();
                    let support=|teams:&[Vec<&PokemonSet>;WORLDS]| {
                        teams.iter().flatten().map(|s|s.species).collect::<BTreeSet<_>>().into_iter()
                            .map(|id|mass[&id][column]).sum::<f64>()
                    };
                    assert!(support(&edited)>support(&initial));
                    for (i,sets) in edited.iter().enumerate() {
                        let changes=initial[i].iter().zip(sets).filter(|(a,b)|!std::ptr::eq(**a,**b)).count();
                        assert!(changes<=usize::from(i!=0));
                        let mut limits=Limits::default();
                        assert!(sampling.visible[i].iter().all(|&(j,k)|limits.add(&pool.teams[j].sets[k])));
                        assert!(sets.iter().all(|s|limits.add(s)));
                    }
                    let worlds=pool.complete(&view,&root.menu,&sampling,edited).unwrap();
                    for (i,world) in worlds.into_iter().enumerate() {
                        serialized.push(world.serialize());
                        let mut restored=world;
                        if i>0 {
                            for j in sampling.numbers.len()..6 {
                                restored.side_two.pokemon.pkmn[j]=baseline[i].side_two.pokemon.pkmn[j].clone();
                            }
                            restored.set_conditional_mechanics();
                        }
                        assert_eq!(restored.serialize(),baseline[i].serialize());
                    }
                }
                (mass,serialized)
            };
            assert_eq!(replay(team,17),replay(&alternate,29));
        }
    }
}
