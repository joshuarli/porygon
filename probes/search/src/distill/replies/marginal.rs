use super::{Action, Choice, DRAWS, Forecast, LegalActions, MctsResult, PlayerView,
    Projection, State, allocation::{Profile,Trials}, live, projected};
use crate::{intervention::{Model,dot},map};

pub(in crate::distill) const WIDTH: usize = 16;
pub(in crate::distill) type Features = [f64;WIDTH];

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(in crate::distill) enum Edit { Restore, Drop }

pub(in crate::distill) const EDITS: [Edit;2] = [Edit::Restore,Edit::Drop];

struct Entry {
    id: usize,
    action: Action,
    kept: bool,
}

struct Menu {
    entries: Vec<Entry>,
    retained: usize,
}

impl Menu {
    fn editable(&self, item: &Entry, edit: Edit) -> bool {
        match edit {
            Edit::Restore => !item.kept,
            Edit::Drop => item.kept && self.retained>1,
        }
    }

    fn apply(&self, proposal: Option<&Proposal>) -> Vec<Action> {
        self.entries.iter().filter_map(|e| {
            let change = proposal.is_some_and(|p|p.id==e.id && self.editable(e,p.edit));
            (change!=e.kept).then_some(e.action)
        }).collect()
    }
}

pub(in crate::distill) struct Proposal {
    pub(in crate::distill) edit: Edit,
    pub(in crate::distill) id: usize,
    pub(in crate::distill) features: Features,
}

pub(in crate::distill) struct Judge(pub(in crate::distill) [Model<WIDTH>;2]);

impl Judge {
    pub(super) fn decode(text: &str, header: &str) -> Option<Self> {
        let mut lines=text.lines();
        if lines.next()?!=header { return None; }
        let mut weights=Vec::new();
        for edit in EDITS {
            let (action,values)=lines.next()?.split_once(' ')?;
            if action!=format!("{edit:?}") { return None; }
            weights.push(super::read_linear(values)?);
        }
        if lines.next().is_some() { return None; }
        Some(Self(weights.try_into().ok()?))
    }

    pub(in crate::distill) fn choose(&self, offers: &[Option<Proposal>;2]) -> Option<usize> {
        let mut best = 0.;
        let mut choice = None;
        for (i,(offer,model)) in offers.iter().zip(&self.0).enumerate() {
            let Some(offer) = offer else { continue; };
            let gain = model.intercept + dot(&model.slopes,&offer.features);
            if gain>best {
                best = gain;
                choice = Some(i);
            }
        }
        choice
    }
}

pub(super) struct Options {
    menus: Vec<Menu>,
    pub(super) alternatives: [Option<Proposal>;2],
}

fn select(menus: &[Menu], mass: &[f64], edit: Edit) -> Option<(usize,usize)> {
    let mut count = vec![0;mass.len()];
    for menu in menus {
        for entry in &menu.entries {
            if menu.editable(entry,edit) { count[entry.id]+=1; }
        }
    }
    let priority = |i:usize| if edit==Edit::Restore {mass[i]} else {-mass[i]};
    count.into_iter().enumerate().filter(|&(_,n)| n>0).max_by(|&(i,n),&(j,m)| {
        n.cmp(&m).then_with(||priority(i).total_cmp(&priority(j))).then(j.cmp(&i))
    })
}

impl Options {
    pub(super) fn new(worlds: &[(State,MctsResult)], forecast: &Forecast, p: &[f64]) -> Option<Self> {
        let profile = Profile::new(worlds,forecast,p)?.features;
        let mut menus = Vec::with_capacity(DRAWS);
        let mass: Vec<_> = p.iter().zip(&forecast.rows).map(|(x,r)|x/r[2]).collect();
        for (state,pilot) in worlds {
            let kept = forecast.restrict(p,state,pilot,live::KEEP,true)?;
            let mut entries = Vec::with_capacity(pilot.s2.len());
            for node in &pilot.s2 {
                let action = node.move_choice;
                let id = forecast.actions.binary_search(&projected(&state.side_two,action)?).ok()?;
                if entries.iter().any(|e: &Entry|e.id==id) { return None; }
                entries.push(Entry {id,action,kept:kept.contains(&action)});
            }
            menus.push(Menu {entries,retained:kept.len()});
        }
        if mass.iter().any(|x| !x.is_finite()) { return None; }
        let alternatives = EDITS.map(|edit| {
            let (id,count) = select(&menus,&mass,edit)?;
            let r = forecast.rows[id];
            let size = menus.iter().map(|m|m.retained).sum::<usize>() as f64/DRAWS as f64;
            let features = [r[0],r[1],r[2],r[3],r[6],r[7],p[id],mass[id],count as f64/DRAWS as f64,
                size,profile[0],profile[1],profile[7],profile[8],profile[9],profile[10]];
            Some(Proposal {edit,id,features})
        });
        if alternatives.iter().flatten().any(|p|p.features.iter().any(|x| !x.is_finite())) { return None; }
        Some(Self {menus,alternatives})
    }

    pub(super) fn apply(&self, world: usize, proposal: Option<&Proposal>) -> Option<Vec<Action>> {
        Some(self.menus.get(world)?.apply(proposal))
    }
}

pub(in crate::distill) struct Root {
    pub(in crate::distill) proposals: [Option<Proposal>;2],
    pub(in crate::distill) choices: [Choice;3],
    pub(in crate::distill) iterations: u64,
}

pub(in crate::distill) fn probe(engine: &Projection, v: &PlayerView<'_>, legal: &LegalActions,
                               key: u64) -> Option<Root> {
    let mut trials = Trials::new(engine,v,legal,key)?;
    let options = Options::new(&trials.worlds,&trials.forecast,&trials.probabilities)?;
    let mut vote = |proposal| {
        let scores = trials.scores([0,1,2,3,4],|_,i|options.apply(i,proposal))?;
        map(scores.iter().max_by(|a,b|a.1.total_cmp(&b.1))?.0,legal)
    };
    let mut choices = [vote(None)?;3];
    for (i,p) in options.alternatives.iter().enumerate() {
        if let Some(p) = p { choices[i+1] = vote(Some(p))?; }
    }
    Some(Root { proposals:options.alternatives, choices, iterations:trials.visits() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use poke_engine::state::PokemonMoveIndex::{M0,M1,M2};

    fn menu(rows: &[(usize,bool)]) -> Menu {
        let entries = rows.iter().map(|&(id,kept)|Entry {
            id,kept,action:Action::Move([M0,M1,M2][id]),
        }).collect();
        Menu {entries,retained:rows.iter().filter(|x|x.1).count()}
    }

    #[test]
    fn change_only_the_chosen_reply_and_preserve_the_local_order() {
        let [a,b,c] = [M0,M1,M2].map(Action::Move);
        let single = menu(&[(1,true),(2,false)]);
        let full = menu(&[(2,false),(1,true),(0,true)]);
        let other = menu(&[(0,true),(2,true)]);
        let restore = Proposal {edit:Edit::Restore,id:2,features:[0.;WIDTH]};
        let drop = Proposal {edit:Edit::Drop,id:1,features:[0.;WIDTH]};
        assert_eq!(full.apply(None),vec![b,a]);
        assert_eq!(full.apply(Some(&restore)),vec![c,b,a]);
        assert_eq!(full.apply(Some(&drop)),vec![a]);
        assert_eq!(single.apply(Some(&drop)),vec![b]);
        assert_eq!(single.apply(Some(&restore)),vec![b,c]);
        assert_eq!(other.apply(Some(&restore)),vec![a,c]);
        assert_eq!(other.apply(Some(&drop)),vec![a,c]);
    }

    #[test]
    fn prioritize_coverage_then_support_adjusted_mass_then_id() {
        let worlds = [menu(&[(2,true),(0,true),(1,false)]),
                      menu(&[(1,false),(2,true),(0,false)])];
        let p = [0.7,0.1,0.2];
        assert_eq!(select(&worlds,&p,Edit::Restore),Some((1,2)));
        assert_eq!(select(&worlds,&p,Edit::Drop),Some((2,1)));
        assert_eq!(select(&worlds,&[0.4,0.2,0.4],Edit::Drop),Some((0,1)));
        assert_eq!(select(&worlds[1..],&p,Edit::Drop),None);
    }
}
