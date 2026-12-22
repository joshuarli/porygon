use super::{Agent,BattleRng,Block,Choice,LegalActions,PlayerView,Projection,Request,Result,
    Runner,SideId,Team,Teams,Trial,Write,engine,menu,play_verified,simple,OPPONENT_MASK};
use crate::{Fnv1a,ItemState,MonView,OwnMoves,PokemonSet,PublicSide,SpeciesId,compatible,hex,map,posterior};
use pikapro::Gender;
use pikapro_validate::{SetInfo,ValidationFormat,Validator};
use pikapro_view::OwnItem;
use porygon::contract::{Stream,rng_for};
use std::{collections::HashMap,sync::Mutex};

type Sets = HashMap<SpeciesId,Vec<PokemonSet>>;
const PROPOSALS: usize = 8;
const DRAWS: usize = 5;
const PAIRS: usize = 128;
pub(crate) const PRIOR: u64 = 8192;

pub(crate) struct Bank {
    sets: Sets,
    validator: Validator,
}

fn condition(m: &MonView, source: &PokemonSet) -> Option<PokemonSet> {
    if m.moves.len()>4 || m.sketched.is_some() { return None; }
    let mut moves = m.moves.iter().map(|seen|seen.id).collect::<Vec<_>>();
    for &id in &source.moves {
        if moves.len()==4 { break; }
        if !moves.contains(&id) { moves.push(id); }
    }
    let mut s = source.clone().with_moves(&moves);
    s.level = m.level;
    s.ability = m.base_ability.known().unwrap_or(s.ability);
    if let Some(item) = m.own_item.of(m.item) { s.item = Some(item); }
    if matches!((m.own_item,m.item),(OwnItem::Held,ItemState::NoItem)) { s.item = None; }
    if m.gender!=Gender::Genderless { s.gender = Some(m.gender); }
    s.tera_type = m.tera_type.or(s.tera_type);
    Some(s)
}

impl Bank {
    fn new() -> Result<Self> {
        Ok(Self {sets:posterior::support::sets(&Teams::gen9ou_uniform()?,PRIOR,true)?,
                 validator:Validator::new(ValidationFormat::gen9_ou())})
    }

    fn member(&self, primary: &Sets, m: &MonView, rng: &mut BattleRng) -> Option<PokemonSet> {
        if m.sketched.is_some() { return None; }
        if let Some(pool) = primary.get(&m.details_species) {
            let exact: Vec<_> = pool.iter().filter(|s|compatible(m,s)
                && (!matches!((m.own_item,m.item),(OwnItem::Held,ItemState::NoItem)) || s.item.is_none())).collect();
            if !exact.is_empty() {
                let mut set = (*rng.sample(&exact)).clone();
                if m.gender!=Gender::Genderless { set.gender = Some(m.gender); }
                return Some(set);
            }
        }
        let proposals = self.sets.get(&m.details_species)?;
        let start = rng.random(proposals.len() as u32) as usize;
        for i in 0..PROPOSALS.min(proposals.len()) {
            let proposal = condition(m,&proposals[(start+i)%proposals.len()])?;
            let (problems,played) = self.validator.check_set(&proposal,&SetInfo::new(&proposal,"",false));
            if problems.is_empty() && played==proposal && compatible(m,&played) {
                return Some(played);
            }
        }
        None
    }

    pub(crate) fn draw(&self, primary: &Sets, side: &PublicSide, rng: &mut BattleRng) -> Option<Team> {
        if side.mons.len()!=6 { return None; }
        let team = Team::new(side.mons.iter().map(|m|self.member(primary,m,rng)).collect::<Option<_>>()?);
        let info = team.sets.iter().map(|s|SetInfo::new(s,"",false)).collect::<Vec<_>>();
        let checked = self.validator.check(&team,&info);
        (checked.problems.is_empty() && checked.team==team).then_some(team)
    }
}

pub(crate) fn extended() -> Result<Projection> {
    attach(engine(super::POLICY)?)
}

#[cfg(porygon_leaf)]
pub(crate) fn guarded(mode: &str) -> Result<Projection> {
    let (rule,n) = mode.split_once(':').ok_or(super::HELP)?;
    let policy = match rule {
        "complete-replies" | "original-replies" => "fitted-replies",
        "complete-visits" => "paced-visits",
        _ => return Err(super::HELP.into()),
    };
    let engine = crate::distill::replies::live::guarded(&format!("guarded-{policy}:{n}"))?;
    let agent = super::with_reserve(engine)?;
    if rule=="original-replies" { Ok(agent) } else { attach(agent) }
}

#[cfg(not(porygon_leaf))]
pub(crate) fn guarded(_: &str) -> Result<Projection> {
    Err("completion matches require the staged donor".into())
}

fn attach(mut agent: Projection) -> Result<Projection> {
    let mut hash = Fnv1a::new();
    hash.write(include_bytes!("completion.rs"));
    agent.name.push_str(&format!("-complete-{}",hex(&hash.digest())));
    agent.completion = Some(Bank::new()?);
    Ok(agent)
}

fn supported(agent: &Projection, v: &PlayerView<'_>, legal: &LegalActions, mut rng: BattleRng) -> bool {
    if legal.request()==Request::Move && !matches!(v.own.active[0].map(|a|a.moves),Some(OwnMoves::Moves(_))) {
        return false;
    }
    let mut offsets = [0;6];
    (0..DRAWS).all(|index| {
        let Some(state) = agent.sample(v,legal,&mut rng,&mut offsets,index) else { return false; };
        let (ours,theirs) = state.root_get_all_options();
        !theirs.is_empty() && ours.iter().any(|&a|map(a,legal).is_some())
    })
}

#[derive(Default)]
struct Counts {
    calls: u64,
    used: [u64;2],
    shared: u64,
}

impl Counts {
    fn passes(&self, pool: &str) -> bool {
        let [base,extended] = self.used;
        self.calls>0 && 5*extended>=4*self.calls && if pool=="sets" {
            50*extended+self.calls>=50*base
        } else { 5*extended>=5*base+self.calls }
    }
}

struct Probe<'a> {
    models: [&'a Projection;2],
    counts: &'a Mutex<Counts>,
    sampler: Mutex<BattleRng>,
}

impl Agent for Probe<'_> {
    fn name(&self) -> &str { "lead-support" }
    fn decide(&self,v:&PlayerView<'_>,legal:&LegalActions,rng:&mut BattleRng) -> Option<Choice> {
        if menu(legal).len()>1 {
            let mut count = self.counts.lock().ok()?;
            let tag = if v.me==SideId::P1 {Stream::AgentP1} else {Stream::AgentP2};
            let mut stream = self.sampler.lock().ok()?;
            let draw = rng_for((u64::from(stream.next_u32())<<32)|u64::from(stream.next_u32()),tag);
            let used = self.models.map(|m|supported(m,v,legal,draw.clone()));
            count.calls+=1;
            for (x,y) in count.used.iter_mut().zip(used) { *x+=u64::from(y); }
            count.shared+=u64::from(used[0] && used[1]);
        }
        self.models[0].reserve.as_ref()?.decide(v,legal,rng)
    }
}

pub(super) fn audit(trial: &Trial, blocks: &[Block<'_>], mut out: impl Write) -> Result<()> {
    let candidate = extended()?;
    eprintln!("models {} {}",trial.actor.name(),candidate.name());
    writeln!(out,"pool\tpeer\tgames\tchoices\tbase\textended\tshared\tpassed").map_err(|e|e.to_string())?;
    let mut passed = true;
    for pool in ["sets","uniform","hybrid"] {
        for peer in ["simple","duel"] {
            let rival: &dyn Agent = if peer=="simple" {&simple::Simple} else {&trial.duel};
            let draws = blocks.iter().filter(|b|b.panel=="a" && b.pool==pool && b.peer==peer)
                .flat_map(|b|b.seeds.iter().copied()).take(PAIRS);
            let counts = Mutex::new(Counts::default());
            let mut games = 0;
            for seed in draws {
                let teams = [trial.draw(pool,seed)?,trial.draw(pool,seed^OPPONENT_MASK)?];
                for me in SideId::BOTH {
                    let tag = if me==SideId::P1 {Stream::AgentP1} else {Stream::AgentP2};
                    let actor = Probe {models:[&trial.actor,&candidate],counts:&counts,
                        sampler:Mutex::new(rng_for(seed^(1<<56),tag))};
                    let mut agents = [rival;2];
                    agents[me.index()] = &actor;
                    play_verified(&Runner::new(agents),teams.clone(),seed)?;
                    games+=1;
                }
            }
            if games!=2*PAIRS { return Err("incomplete support window".into()); }
            let c = counts.into_inner().map_err(|_|"lost support ledger")?;
            let ok = c.passes(pool);
            passed &= ok;
            writeln!(out,"{pool}\t{peer}\t{games}\t{}\t{}\t{}\t{}\t{ok}",c.calls,c.used[0],c.used[1],c.shared)
                .map_err(|e|e.to_string())?;
        }
    }
    if !passed { return Err("support screen failed".into()); }
    Ok(())
}

fn matched(fit: u64, paced: u64) -> bool {
    paced>0 && u128::from(fit.abs_diff(paced))*20<=u128::from(paced)
}

pub(super) fn verify(trial: &Trial, plan: &[Block<'_>], mode: &str, root: &std::path::Path) -> Result<()> {
    let mut coverage = true;
    let mut spending = true;
    let mut transfer = 0;
    let mut guidance = 0;
    let mut checked = 0;
    for (panel,width,_) in super::PHASES {
        let selected = match mode {
            "trial" => panel=="a" || panel=="b",
            "smoke" | "calibration" | "confirmation" => panel==mode,
            _ => return Err(super::HELP.into()),
        };
        if !selected { continue; }
        let blocks: Vec<_> = plan.iter().filter(|b|b.panel==panel).collect();
        if blocks.len()!=6*width { return Err("incomplete transfer schedule".into()); }
        for source in blocks.chunks_exact(2*width) {
            let mut fit = 0;
            let mut paced = 0;
            let pool = source[0].pool;
            for cell in source.chunks_exact(width) {
                let mut totals = super::Totals::default();
                for &block in cell {
                    let file = root.join(format!("{:03}.tsv",block.index));
                    let text = std::fs::read_to_string(&file).map_err(|e|format!("{file:?}: {e}"))?;
                    trial.verify(block,&text,&mut totals)?;
                    checked+=1;
                }
                let w = totals.work;
                let cover = w.searches>0 && w.searches*5>=(w.searches+w.backups)*4;
                coverage &= cover;
                fit += w.ns;
                paced += totals.peers[1].ns;
                println!("{panel}/{pool}/{} coverage={cover} fit={} original={} paced={}",
                    cell[0].peer,w.encode(),totals.peers[0].encode(),totals.peers[1].encode());
                if mode=="trial" {
                    let [original,visits,lead] = totals.report(cell[0],true);
                    if pool!="sets" { transfer+=original+lead; }
                    guidance+=visits;
                }
            }
            let ok = matched(fit,paced);
            spending &= ok;
            println!("{panel}/{pool} fit_ns={fit} paced_ns={paced} matched={ok}");
        }
    }
    println!("blocks={checked} coverage={coverage} spending={spending} transfer={transfer} guidance={guidance}");
    if mode!="smoke" && !spending { return Err("unmatched search CPU".into()); }
    if mode=="trial" && (!coverage || transfer!=16 || guidance!=12) {
        return Err("incomplete transfer or guidance evidence".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pikapro_view::{AbilityState,RevealedMove};

    #[test]
    fn calibration_is_two_sided_and_includes_the_boundary() {
        assert!(matched(95,100) && matched(105,100));
        assert!(!matched(0,0) && !matched(94,100) && !matched(106,100));
        assert!(matched(u64::MAX,u64::MAX));
    }

    #[test]
    fn rebuild_from_public_information_and_check_whole_team_clauses() {
        let mut side = PublicSide::default();
        let mut sets = Sets::new();
        let original = Teams::gen9ou_uniform().unwrap().generate(72000).unwrap();
        for set in &original.sets {
            let mut m = MonView { species:set.species,details_species:set.species,level:set.level,
                base_ability:AbilityState::Known(set.ability),tera_type:set.tera_type,
                item:set.item.map_or(ItemState::NoItem,ItemState::Known),..Default::default() };
            for &id in &set.moves { m.moves.push(RevealedMove {id,..Default::default()}); }
            side.mons.push(m);
            let mut partial = set.clone();
            partial.moves.pop();
            partial.item = None;
            partial.tera_type = None;
            sets.insert(set.species,vec![partial]);
        }
        let bank = Bank { sets,validator:Validator::new(ValidationFormat::gen9_ou()) };
        let mut rng = rng_for(0,Stream::AgentP1);
        let prior = Sets::new();
        assert_eq!(bank.draw(&prior,&side,&mut rng),Some(original));
        let saved = side.mons[1];
        side.mons[1] = side.mons[0];
        assert!(bank.draw(&prior,&side,&mut rng).is_none());
        side.mons[1] = saved;
        side.mons[0].sketched = Some(side.mons[0].moves[0].id);
        assert!(bank.draw(&prior,&side,&mut rng).is_none());
        side.mons.pop();
        assert!(bank.draw(&prior,&side,&mut rng).is_none());
    }

    #[test]
    fn count_all_choices_and_check_both_availability_and_transfer() {
        let passes = |pool,b,c|Counts {calls:100,used:[b,c],shared:0}.passes(pool);
        assert!(passes("sets",100,98));
        assert!(!passes("sets",100,97));
        assert!(passes("uniform",60,80));
        assert!(!passes("hybrid",0,79));
        assert!(!passes("hybrid",70,89));
        assert!(!Counts::default().passes("sets"));
    }
}
