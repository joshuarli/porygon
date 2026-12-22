use super::{Format,PlayerView,Pool,Result,SpeciesId,State,WORLDS,bench,number};
use crate::{Action,norm};
use std::collections::BTreeMap;

pub(super) const FIELDS:&str="revealed\tknown\tactive_tickets\tprior_tickets\tcontaining\toffsets\tprobability\tpresent\toffered\tdistinct\tunique_hidden";

pub(super) fn name(id:SpeciesId) -> String {
    norm(Format::gen9_random_battle().dex.species(id).name)
}

#[derive(Default)]
struct Counts {
    present:usize,
    offered:usize,
}

pub(super) struct Snapshot {
    known:Vec<String>,
    numbers:Vec<i16>,
    teams:Vec<usize>,
    coverage:BTreeMap<String,Counts>,
}

pub(super) fn snapshot(pool:&Pool, view:&PlayerView<'_>, worlds:&[State]) -> Option<Snapshot> {
    let side=view.foe_side();
    let active=usize::from(side.active(0)?.0);
    if worlds.len()!=WORLDS || side.mons.len()>6 { return None; }
    let lead=view.public.turn==1 && side.mons.len()==1;
    let tickets=pool.tickets(side.mons.get(active)?,lead)?;
    let known=side.mons.iter().map(|m|name(m.species)).collect();
    let numbers=side.mons.iter().map(|m|number(m.details_species)).collect();
    let mut coverage=BTreeMap::<String,Counts>::new();
    for state in worlds {
        for mon in &state.side_two.pokemon.pkmn {
            coverage.entry(mon.id.to_string()).or_default().present+=1;
        }
        for reply in state.root_get_all_options().1 {
            if let Action::Switch(index)=reply {
                let id=state.side_two.pokemon.pkmn[index as usize].id.to_string();
                coverage.get_mut(&id)?.offered+=1;
            }
        }
    }
    Some(Snapshot {known,numbers,teams:tickets.into_iter().map(|(i,_)|i).collect(),coverage})
}

impl Snapshot {
    fn opportunities(&self, pool:&Pool, id:SpeciesId) -> (usize,usize) {
        let mut containing=0;
        let mut offsets=0;
        for &i in &self.teams {
            let donor=&pool.teams[i];
            if !donor.sets.iter().any(|m|m.species==id) { continue; }
            containing+=1;
            offsets+=(0..6).filter(|&j|bench(donor,&self.numbers,j).any(|m|m.species==id)).count();
        }
        (containing,offsets)
    }

    pub(super) fn describe(self, pool:&Pool, target:&str) -> Result<String> {
        let visible=self.known.iter().any(|s|s==target);
        let mut matches=pool.members.iter().filter(|(id,_)|name(**id)==target);
        let (prior,containing,offsets)=match matches.next() {
            Some((&id,rows)) => {
                if matches.next().is_some() { return Err("ambiguous species name".into()); }
                let (n,m)=self.opportunities(pool,id);
                (rows.len(),n,m)
            }
            None => (0,0,0),
        };
        let absent=Counts::default();
        let actual=self.coverage.get(target).unwrap_or(&absent);
        let (present,offered)=(actual.present,actual.offered);
        if present>WORLDS || offered>present || (!visible && present>0 && offsets==0) {
            return Err("inconsistent projected switch support".into());
        }
        let distinct=self.coverage.values().filter(|c|c.offered>0).count();
        let hidden=self.coverage.keys().filter(|k|!self.known.contains(k)).count();
        let p=offsets as f64/(self.teams.len()*6) as f64;
        let probability=if visible { 1. } else { 1.-(1.-p).powi(WORLDS as i32) };
        Ok(format!("{}\t{}\t{}\t{prior}\t{containing}\t{offsets}\t{probability:.9}\t{present}\t{offered}\t{distinct}\t{hidden}",
                   self.known.len(),usize::from(visible),self.teams.len()))
    }
}

#[test]
fn every_hidden_slot_is_filled_by_the_first_unseen_species_in_cyclic_order() {
    let source=super::generator().unwrap();
    let pool=Pool::build(&source,2).unwrap();
    let team=&pool.teams[0];
    let numbers:Vec<_>=team.sets.iter().map(|s|number(s.species)).collect();
    for seen in 1..=6 {
        let snapshot=Snapshot {known:vec![],numbers:numbers[..seen].to_vec(),teams:vec![0],coverage:BTreeMap::new()};
        for (i,m) in team.sets.iter().enumerate() {
            assert_eq!(snapshot.opportunities(&pool,m.species),(1,if i<seen { 0 } else { 6 }));
        }
        for offset in 0..6 {
            let members:Vec<_>=bench(team,&numbers[..seen],offset).map(|s|number(s.species)).collect();
            assert_eq!(members.len(),6-seen);
            assert!(members.iter().all(|n|!numbers[..seen].contains(n)));
        }
    }
    let external=pool.teams[1].sets.iter().map(|m|number(m.species)).find(|id|!numbers.contains(id)).unwrap();
    let snapshot=Snapshot {known:vec![],numbers:vec![numbers[0],external],teams:vec![0],coverage:BTreeMap::new()};
    let offsets=team.sets.iter().map(|m|snapshot.opportunities(&pool,m.species).1).sum::<usize>();
    assert_eq!(offsets,24);
    assert!(team.sets[1..].iter().all(|m|snapshot.opportunities(&pool,m.species).1<6));
}
