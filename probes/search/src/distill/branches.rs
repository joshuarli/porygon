use super::{Agent, BattleRng, Choice, Fnv1a, LegalActions, Manifest, PlayerView, Projection,
    Request, Result, Runner, Shard, SideId, Teacher, Teams, checksum, continuations, fit,
    format_choice, generation, hex, interrupt, play_verified, replies, series::{FOLLOW, Meter}};
use crate::{close_alternative, intervention::indicators};
use porygon::{Outcome, contract::{Stream,rng_for,stream_seed}};
use std::{fmt::Write, fs, io::{BufRead,BufReader,Write as _}, path::Path, sync::Mutex};

pub(super) type Prefix = [Vec<Choice>;2];
const WIDTH: usize = 12;
type Features = [f64;WIDTH];

mod learn;
mod preference;
pub(super) mod single;
pub(super) mod depth;

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Target { Close, Tera }

fn ordinary(menu: &[crate::SlotAction], chosen: usize) -> Option<usize> {
    use crate::SlotAction;
    let SlotAction::Move {index,target,gimmick:Some(pikapro::Gimmick::Terastallize)} = *menu.get(chosen)?
        else { return None; };
    menu.iter().position(|&a|a==SlotAction::Move {index,target,gimmick:None})
}

struct Root {
    index: usize,
    other: Choice,
    x: Features,
}

#[derive(Default)]
pub(super) struct Positions {
    attempts: Vec<(SideId,Vec<Choice>)>,
    moves: [usize;2],
    roots: [Option<Root>;2],
    candidates: [Vec<usize>;2],
    early: [Vec<depth::Candidate>;2],
}

fn stream(me: SideId) -> Stream {
    match me { SideId::P1 => Stream::AgentP1, SideId::P2 => Stream::AgentP2 }
}

fn runner_up(p: &[f64], winner: usize) -> Option<usize> {
    let other = (0..p.len()).filter(|&j| j!=winner).max_by(|&a,&b|p[a].total_cmp(&p[b]))?;
    close_alternative(*p.get(winner)?,p[other]).then_some(other)
}

fn margins(p: &[f64], first:usize, next:usize, counts:&str) -> Option<[f64;10]> {
    let mut margin = [0.;10];
    if counts.split(';').count()!=margin.len() { return None; }
    for (index,raw) in counts.split(';').enumerate() {
        let votes = raw.split(',').map(|v|v.parse::<u32>().ok()).collect::<Option<Vec<_>>>()?;
        let sum = votes.iter().try_fold(0u32,|x,&y|x.checked_add(y))?;
        if sum==0 || votes.len()!=p.len() { return None; }
        *margin.get_mut(index)? = (f64::from(*votes.get(next)?)-f64::from(*votes.get(first)?))/f64::from(sum);
    }
    Some(margin)
}

fn mean(xs:&[f64]) -> f64 { xs.iter().sum::<f64>()/xs.len() as f64 }

fn features(p: &[f64], first: usize, next: usize, counts: &str, a: [f64;4], b: [f64;4]) -> Option<Features> {
    let margin=margins(p,first,next,counts)?;
    let raw = mean(&margin[..5]);
    let filtered = mean(&margin[5..]);
    let spread = |xs: &[f64],m:f64| (xs.iter().map(|x|(x-m).powi(2)).sum::<f64>()/5.).sqrt();
    let wins = |xs: &[f64]| xs.iter().filter(|x| **x>0.).count() as f64/5.;
    Some([*p.get(first)?,*p.get(next)?,raw,filtered,spread(&margin[..5],raw),spread(&margin[5..],filtered),
        wins(&margin[..5]),wins(&margin[5..]),b[0]-a[0],b[1]-a[1],b[2]-a[2],b[3]-a[3]])
}

impl Positions {
    pub(super) fn record(&mut self, me: SideId, retry: bool, request: Request, choice: Choice) -> Option<()> {
        if retry {
            let (side,attempts) = self.attempts.last_mut()?;
            if *side!=me { return None; }
            attempts.push(choice);
        } else {
            self.moves[me.index()] += usize::from(request==Request::Move);
            self.attempts.push((me,vec![choice]));
        }
        Some(())
    }

    pub(super) fn tera(&mut self, v: &PlayerView<'_>, legal: &LegalActions, chosen:usize,
                       votes:&[f64], counts:&str) -> Option<()> {
        use pikapro::data::{MoveCategory,TypeSet};
        let menu=legal.slot(0);
        let Some(next)=ordinary(menu,chosen) else { return Some(()); };
        if counts.split(';').count()!=10 { return Some(()); }
        let i=v.me.index();
        if self.roots[i].is_some() { return None; }
        let crate::SlotAction::Move {index,..}=menu[chosen] else { return None; };
        let crate::OwnMoves::Moves(moves)=v.own.active[0]?.moves else { return None; };
        let m=v.public.config.dex.move_(moves.get(index as usize)?.id);
        let own=v.own.mons.first()?;
        let enemy=v.foe_side().active(0)?.1;
        let opponent=v.public.types(v.me.foe(),0)?;
        let risk=|types| [Some(opponent.primary),opponent.secondary].into_iter().flatten()
            .map(|ty|f64::from(ty.against_set(types).apply(100))/100.).fold(0.,f64::max);
        let margin=margins(votes,chosen,next,counts)?;
        let x=[
            *votes.get(chosen)?,*votes.get(next)?,mean(&margin[..5]),mean(&margin[5..]),
            f64::from(own.hp)/f64::from(own.max_hp.max(1)),
            f64::from(enemy.hp.hp)/f64::from(enemy.hp.max.max(1)),
            v.my_side().standing() as f64/6.,v.foe_side().standing() as f64/6.,
            f64::from(m.category!=MoveCategory::Status && m.ty==own.tera_type),-1.,
            risk(v.public.types(v.me,0)?)-risk(TypeSet::mono(own.tera_type)),
            f64::from(v.foe_side().tera_used),
        ];
        self.roots[i]=Some(Root {index:self.attempts.len().checked_sub(1)?,other:Choice::single(menu[next]),x});
        Some(())
    }

    pub(super) fn consider(&mut self, seed: u64, v: &PlayerView<'_>, legal: &LegalActions,
                          first: usize, p: &[f64], counts: &str) -> Option<()> {
        let i = v.me.index();
        if counts.split(';').count()!=10 { return Some(()); }
        let skip = 4*(stream_seed(seed^(1<<53),stream(v.me)) as usize & 3);
        if self.candidates[i].len()<3 && self.moves[i]>skip {
            self.candidates[i].push(self.attempts.len().checked_sub(1)?);
        }
        let skip = 2*(stream_seed(seed^(1<<59),stream(v.me)) as usize & 3);
        if self.roots[i].is_some() || self.moves[i]<=skip {
            return Some(());
        }
        let Some(next) = runner_up(p,first) else { return Some(()); };
        let menu = legal.slot(0);
        let a = indicators(v,*menu.get(first)?).ok()?;
        let b = indicators(v,*menu.get(next)?).ok()?;
        self.roots[i] = Some(Root { index:self.attempts.len().checked_sub(1)?, other:Choice::single(menu[next]),
            x:features(p,first,next,counts,a,b)? });
        Some(())
    }

    fn prefix(&self, tape: &Shard, me: SideId, root: &Root, change: bool) -> Result<Prefix> {
        self.intervene(tape,me,root.index,change.then_some(root.other))
    }

    fn intervene(&self, tape: &Shard, me: SideId, index: usize, action: Option<Choice>) -> Result<Prefix> {
        let decision = tape.decisions.get(index).ok_or("missing intervention")?;
        if decision.side!=me || self.attempts.len()!=tape.decisions.len() {
            return Err("intervention index drift".into());
        }
        let mut prefix = Prefix::default();
        for (k,(d,(side,choices))) in tape.decisions.iter().zip(&self.attempts).enumerate() {
            if d.request>decision.request { break; }
            if *side!=d.side || d.choice!=format_choice(choices.last().ok_or("empty request")?,1) {
                return Err("attempt sequence drift".into());
            }
            if k==index {
                prefix[me.index()].push(action.unwrap_or(choices[0]));
            } else {
                prefix[d.side.index()].extend_from_slice(choices);
            }
        }
        Ok(prefix)
    }
}

struct Continuation<'a> {
    teacher: Teacher<'a>,
    forced: &'a [Choice],
    state: Mutex<(usize,BattleRng)>,
}

impl Agent for Continuation<'_> {
    fn name(&self) -> &str { self.teacher.name() }
    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, _: &mut BattleRng) -> Option<Choice> {
        let mut state = self.state.lock().ok()?;
        if let Some(&action) = self.forced.get(state.0) {
            state.0+=1;
            Some(action)
        } else {
            self.teacher.decide(v,legal,&mut state.1)
        }
    }
}

struct Study {
    target: Target,
    teams: Teams,
    engine: Projection,
    parent: Manifest,
    identity: String,
}

impl Study {
    fn new() -> Result<Self> { Self::for_target(Target::Close) }

    fn for_target(target: Target) -> Result<Self> {
        let engine = replies::live::guarded(&format!("guarded-fitted-replies:{FOLLOW}"))?;
        let parent = generation::corpus()?;
        let mut hash = Fnv1a::new();
        for bytes in [include_bytes!("branches.rs").as_slice(),include_bytes!("../distill.rs"),
                      include_bytes!("fit.rs"),include_bytes!("generation.rs"),include_bytes!("series.rs"),
                      include_bytes!("../intervention.rs"),engine.name().as_bytes(),&parent.hash()] {
            hash.write(bytes);
        }
        if target==Target::Tera { hash.write(b"defer-tera-1"); }
        Ok(Self { target,teams:Teams::gen9ou_sets()?, engine,parent,identity:hex(&hash.digest()) })
    }

    fn manifest(&self, me: SideId, change: bool, parent_id: &str) -> Manifest {
        Manifest::gen9ou("pikapro-teams:sets",&format!("paired-filter-1-{}-{me:?}-{change}-{parent_id}",self.identity))
    }

    fn play(&self, seed: u64, me: SideId, prefix: &Prefix, manifest: &Manifest) -> Result<String> {
        let buffer = Mutex::new(String::new());
        let draw = seed ^ (1<<(61+me.index()));
        let players = SideId::BOTH.map(|side|Continuation {
            teacher:Teacher {engine:&self.engine,trace:&buffer}, forced:&prefix[side.index()],
            state:Mutex::new((0,rng_for(draw,stream(side)))),
        });
        let game = play_verified(&Runner::new([&players[0],&players[1]]),continuations::matchup(&self.teams,seed)?,seed)?;
        let trace = buffer.into_inner().map_err(|_|"lost continuation")?;
        let row = format!("{seed}\t{}\t{}\t{}{trace}",game.outcome.as_str(),game.turns,game.decisions.len());
        Ok(format!("{}\t{row}",checksum(manifest,seed,game,&row)))
    }
}

fn points(me: SideId, outcome: Option<Outcome>) -> Result<f64> {
    Ok(match outcome {
        Some(Outcome::P1) => f64::from(me==SideId::P1),
        Some(Outcome::P2) => f64::from(me==SideId::P2),
        Some(Outcome::Draw) => 0.5,
        _ => return Err("unfinished branch".into()),
    })
}

struct Example {
    x: Features,
    scores: [f64;2],
}

type Game = [Option<Example>;2];

#[derive(Default)]
struct Summary {
    cost: Meter,
    pairs: [usize;2],
    wins: [usize;2],
    tied: usize,
    requests: u64,
    conserve: usize,
}

impl Summary {
    fn add(&mut self, game: &Game) {
        for (i,example) in game.iter().enumerate() {
            if let Some(row) = example {
                self.pairs[i]+=1;
                self.wins[0]+=usize::from(row.scores[0]>row.scores[1]);
                self.wins[1]+=usize::from(row.scores[0]<row.scores[1]);
                self.tied+=usize::from(row.scores[0]==row.scores[1]);
                self.conserve+=usize::from(row.x[9]<0.);
            }
        }
    }
}

fn lines(path: &Path) -> Result<impl Iterator<Item=std::io::Result<String>>> {
    Ok(BufReader::new(fs::File::open(path)?).lines())
}

enum Data {
    Collect(String),
    Verify(std::io::Lines<BufReader<fs::File>>),
}

impl Data {
    fn row(&mut self, key: &str, produce: impl FnOnce() -> Result<String>) -> Result<String> {
        match self {
            Self::Collect(out) => {
                let text = produce()?;
                writeln!(out,"{key}\t{text}")?;
                Ok(text)
            }
            Self::Verify(input) => {
                let line = input.next().ok_or("short branch archive")??;
                Ok(line.strip_prefix(key).and_then(|s|s.strip_prefix('\t'))
                    .ok_or("branch key drift")?.to_owned())
            }
        }
    }
}

impl Study {
    fn paired(&self, tape: &Shard, roots: &Positions, me: SideId, root: &Root, parent_id: &str,
              data: &mut Data, cost: &mut Meter) -> Result<[f64;2]> {
        let seed = tape.match_seed;
        let request = tape.decisions.get(root.index).ok_or("missing pair")?.request;
        let mut scores = [0.;2];
        let reverse = (seed as usize+me.index())%2==1;
        for change in [reverse,!reverse] {
            let prefix = roots.prefix(tape,me,root,change)?;
            let manifest = self.manifest(me,change,parent_id);
            let key = format!("{seed}\t{me:?}\t{request}\t{}",u8::from(change));
            let text = data.row(&key,||self.play(seed,me,&prefix,&manifest))?;
            let report = fit::replay(&manifest,continuations::matchup(&self.teams,seed)?,seed,
                                     &text,fit::Purpose::Continuation(&prefix))?;
            for meter in report.meters { cost.add(&meter); }
            scores[usize::from(change)] = points(me,report.outcome)?;
        }
        Ok(scores)
    }

    fn game(&self, seed: u64, line: &str, data: &mut Data, summary: &mut Summary,
            mut visit: impl FnMut(&Shard,SideId,u32,[Choice;2],[f64;2]) -> Result<()>) -> Result<Game> {
        let parent = fit::replay(&self.parent,continuations::matchup(&self.teams,seed)?,seed,line,fit::Purpose::Roots(self.target))?;
        if parent.meters.iter().any(|m|m.ns==0) { return Err("missing parent work".into()); }
        let tape = parent.tape.ok_or("missing self-play tape")?;
        let parent_id = line.split_once('\t').ok_or("missing parent digest")?.0;
        let mut result = [None,None];
        for me in SideId::BOTH {
            let i = me.index();
            let Some(root) = &parent.roots.roots[i] else {
                if data.row(&format!("{seed}\t{me:?}\t0"),||Ok("-".into()))?!="-" {
                    return Err("unexpected intervention".into());
                }
                continue;
            };
            let request = tape.decisions[root.index].request;
            summary.requests+=u64::from(request);
            let scores = self.paired(&tape,&parent.roots,me,root,parent_id,data,&mut summary.cost)?;
            visit(&tape,me,request,[parent.roots.attempts[root.index].1[0],root.other],scores)?;
            result[i] = Some(Example {x:root.x,scores});
        }
        summary.add(&result);
        Ok(result)
    }
}

fn block(name: &str, block: usize, path: &Path,
         mut visit: impl FnMut(u64,&str,&mut Data) -> Result<()>) -> Result<()> {
    let range = generation::block(name,block)?;
    let mut parents = lines(path)?.skip((range.start-generation::seeds(name)?.start) as usize);
    let mut data = Data::Collect(String::new());
    for seed in range {
        let line = parents.next().ok_or("short parent archive")??;
        visit(seed,&line,&mut data)?;
    }
    interrupt::checkpoint();
    if let Data::Collect(rows) = data { std::io::stdout().lock().write_all(rows.as_bytes())?; }
    Ok(())
}

fn collect(study: &Study, name: &str, index: usize, path: &Path) -> Result<()> {
    let mut summary = Summary::default();
    block(name,index,path,|seed,line,data| {
        study.game(seed,line,data,&mut summary,|_,_,_,_,_|Ok(())).map(drop)
    })
}

fn verify(study: &Study, name: &str, path: &Path, branches: &Path) -> Result<Vec<(u64,Game)>> {
    println!("{name} source={} continuation={}",study.identity,study.engine.name());
    verify_using(name,path,branches,study,|_,_,_,_,_|Ok(()))
}

pub(super) fn review(name: &str, path: &Path, branches: &Path,
                    mut visit: impl FnMut(u64,u32,&PlayerView<'_>,&LegalActions,[Choice;2],[f64;2]) -> Result<()>) -> Result<()> {
    let mut study = Study::new()?;
    study.identity = "88759359175ff3a4bbe48d5d32c35b01ca6f5cfd5c922c5fa7a396f69857a067".to_owned();
    let inspect = |tape: &Shard,me: SideId,request: u32,pair: [Choice;2],scores: [f64;2]| {
        let seed = tape.match_seed;
        let mut seen = false;
        continuations::replay(continuations::matchup(&study.teams,seed)?,tape,me,|n,v,shown,_,_| {
            if n==request {
                if seen || shown.request()!=Request::Move || v.own.updated {
                    return Err("unexpected decision for reanalysis".into());
                }
                seen = true;
                visit(seed,n,v,shown,pair,scores)?;
            }
            Ok(())
        })?;
        if !seen { return Err("missing reanalysis decision".into()); }
        Ok(())
    };
    verify_using(name,path,branches,&study,inspect)?;
    Ok(())
}

fn verify_using(name: &str, path: &Path, branches: &Path, study: &Study,
                mut visit: impl FnMut(&Shard,SideId,u32,[Choice;2],[f64;2]) -> Result<()>) -> Result<Vec<(u64,Game)>> {
    let mut data = Data::Verify(BufReader::new(fs::File::open(branches)?).lines());
    let mut parents = lines(path)?;
    let mut summary = Summary::default();
    let mut games = Vec::new();
    for seed in generation::seeds(name)? {
        interrupt::checkpoint();
        let line = parents.next().ok_or("short parent archive")??;
        games.push((seed,study.game(seed,&line,&mut data,&mut summary,&mut visit)?));
    }
    let Data::Verify(mut rows) = data else { unreachable!() };
    if parents.next().is_some() || rows.next().is_some() {
        return Err("extra archive rows".into());
    }
    println!("games={} pairs={:?} requests={} conservation={} first_second={:?} tied={}\n{:?}",
        games.len(),summary.pairs,summary.requests,summary.conserve,summary.wins,summary.tied,summary.cost);
    Ok(games)
}

pub(super) fn run(args: &[String]) -> Result<()> {
    let (target,args)=match args {
        [kind,rest @ ..] if kind=="tera" => (Target::Tera,rest),
        _ => (Target::Close,args),
    };
    match args {
        [cmd,name,block,path] if cmd=="collect" => collect(&Study::for_target(target)?,name,block.parse()?,path.as_ref()),
        [cmd,name,path,branches] if cmd=="verify" => verify(&Study::for_target(target)?,name,path.as_ref(),branches.as_ref()).map(drop),
        [cmd,train,a,test,b,dir] if cmd=="fit" => learn::run(&Study::for_target(target)?,train.as_ref(),a.as_ref(),test.as_ref(),b.as_ref(),dir.as_ref()),
        [cmd,train,a,test,b,dir] if cmd=="prefer" && target==Target::Close => preference::run(train.as_ref(),a.as_ref(),test.as_ref(),b.as_ref(),dir.as_ref()),
        _ => Err(super::HELP.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SlotAction;
    use porygon::contract::Decision;
    use SideId::{P1,P2};

    #[test]
    fn defer_only_the_same_legal_move_without_tera() {
        use pikapro::Gimmick::Terastallize;
        let slot=|index,gimmick|SlotAction::Move {index,target:None,gimmick};
        let menu=[slot(2,None),slot(1,Some(Terastallize)),SlotAction::Switch(1),slot(1,None)];
        assert_eq!(ordinary(&menu,1),Some(3));
        assert_eq!(ordinary(&menu[..3],1),None);
        for j in [0,2,3,4] { assert_eq!(ordinary(&menu,j),None); }
        assert!(run(&["tera".into(),"prefer".into(),"a".into(),"b".into(),"c".into(),"d".into(),"e".into()]).is_err());
    }

    #[test]
    fn runner_up_requires_positive_support_and_takes_the_last_tie() {
        assert_eq!(runner_up(&[0.5,0.4,0.4],0),Some(2));
        assert_eq!(runner_up(&[0.6,0.4],0),None);
        assert_eq!(runner_up(&[0.,0.],1),None);
        assert_eq!(runner_up(&[1.],0),None);
    }

    #[test]
    fn contrasts_use_normalized_votes_and_the_acting_seat() {
        let raw = vec!["100,900";5];
        let later = vec!["4500,1500";5];
        let rows = [raw,later].concat().join(";");
        let a = [0.,1.,0.,1.];
        let b = [1.,0.,0.,0.];
        let x = features(&[0.55,0.45],0,1,&rows,a,b).unwrap();
        assert_eq!(x,[0.55,0.45,0.8,-0.5,0.,0.,1.,0.,1.,-1.,0.,-1.]);
        assert!(features(&[0.55,0.45],0,1,"100,900",a,b).is_none());
        assert_eq!(points(P1,Some(Outcome::P2)).unwrap(),0.);
        assert_eq!(points(P2,Some(Outcome::P2)).unwrap(),1.);
        assert_eq!(points(P2,Some(Outcome::Draw)).unwrap(),0.5);
        assert!(points(P1,Some(Outcome::Aborted)).is_err());
    }

    #[test]
    fn preserve_prior_refusals_and_peer_attempts_but_reopen_the_actors_retry() {
        let [a,b,c] = [1,2,3].map(|i|Choice::single(SlotAction::Switch(i)));
        let mut game = Positions::default();
        assert!(game.record(P2,true,Request::Move,a).is_none());
        let mut moves = Vec::new();
        for (request,side,first,accepted) in [(1,P1,a,b),(1,P2,c,c),(2,P1,c,b),(2,P2,b,a),(3,P1,a,a)] {
            game.record(side,false,Request::Move,first).unwrap();
            if first!=accepted { game.record(side,true,Request::Move,accepted).unwrap(); }
            moves.push(Decision { request,side,choice:format_choice(&accepted,1) });
        }
        let mut tape = Shard::new(&Manifest::gen9ou("fixture","prefix"),42,false,Outcome::P1,3,moves);
        assert_eq!(game.moves,[3,2]);
        let root = Root {index:2,other:a,x:[0.;12]};
        assert_eq!(game.prefix(&tape,P1,&root,false).unwrap(),[vec![a,b,c],vec![c,b,a]]);
        assert_eq!(game.prefix(&tape,P1,&root,true).unwrap(),[vec![a,b,a],vec![c,b,a]]);
        let root = Root {index:3,other:c,x:[0.;12]};
        assert_eq!(game.prefix(&tape,P2,&root,true).unwrap(),[vec![a,b,c,b],vec![c,c]]);
        tape.decisions[1].choice = format_choice(&a,1);
        assert!(game.prefix(&tape,P2,&root,true).is_err());
    }

    #[test]
    fn branch_replay_binds_the_script_arm_and_every_live_call() {
        if !crate::tests::isolated_process() { return; }
        let study = Study::new().unwrap();
        let seed = 809369600;
        let manifest = study.manifest(P1,false,"fixture");
        let lead = Choice::team(&[0,1,2,3,4,5]);
        let mut prefix = [vec![lead],vec![lead]];
        let line = study.play(seed,P1,&prefix,&manifest).unwrap();
        let replay = |m: &Manifest,p: &Prefix|fit::replay(m,continuations::matchup(&study.teams,seed).unwrap(),seed,
                                       &line,fit::Purpose::Continuation(p));
        let report = replay(&manifest,&prefix).unwrap();
        assert!(report.meters.iter().all(|m|m.calls>0 && m.ns>0 && m.samples>0));
        assert!(replay(&study.manifest(P1,true,"fixture"),&prefix).is_err());
        assert!(replay(&study.manifest(P2,false,"fixture"),&prefix).is_err());
        assert!(replay(&study.manifest(P1,false,"mutated"),&prefix).is_err());
        prefix[0][0]=Choice::team(&[1,0,2,3,4,5]);
        assert!(replay(&manifest,&prefix).is_err());
        prefix[0][0]=lead;
        prefix[1].clear();
        assert!(replay(&manifest,&prefix).is_err());
    }
}
