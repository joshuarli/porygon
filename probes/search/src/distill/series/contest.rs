use super::{FOLLOW,Match,Meter,Panel,Result,SideId,award,lower_at};
use super::super::{HELP,deadline::Costs};
use std::path::Path;

const POLICIES: [&str;6] = ["focus-replies","narrow-replies","wide-replies",
    "uncertain-replies","budget-replies","regret-replies"];
const THRESHOLD: f64 = 3200.;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct Player {
    pub(super) policy: &'static str,
    pub(super) batches: u32,
}

impl Player {
    fn parse(policy: &str, batches: &str) -> Result<Self> {
        let policy=POLICIES.into_iter().find(|&p|p==policy).ok_or("unknown allocation policy")?;
        let n=batches.parse()?;
        if !(FOLLOW-1..=FOLLOW+1).contains(&n) { return Err("unexpected allocation budget".into()); }
        Ok(Self {policy,batches:n})
    }

    fn matches(self) -> Result<Match> { Match::new(Panel::Allocation(self)) }

    fn calibrate(self, window: &Window) -> Option<Self> {
        if !window.reliable() { return None; }
        if window.matched() { return Some(self); }
        if self.batches!=FOLLOW { return None; }
        let [fit,base]=window.costs;
        let batches=if fit.cpu_ns>base.cpu_ns { FOLLOW-1 } else { FOLLOW+1 };
        Some(Self {batches,..self})
    }
}

#[derive(Default)]
pub(super) struct Window {
    costs: [Costs;2],
    work: [Meter;2],
    pub(super) played: Vec<f64>,
    pub(super) adjudicated: Vec<f64>,
}

fn result(label: &str, scores: &[f64]) -> (f64,f64) {
    let n=scores.len() as f64;
    let points=scores.iter().sum::<f64>()+n;
    let score=points/(2.*n);
    let lower=(1.+lower_at(scores,THRESHOLD))/2.;
    let mut hist=[0;5];
    for x in scores { hist[((1.+x)*2.) as usize]+=1; }
    println!("{label} points={points} score={score:.8} lower={lower:.8} hist={hist:?}");
    (score,lower)
}

impl Window {
    fn matched(&self) -> bool { self.costs[0].matched(&self.costs[1]) }
    fn reliable(&self) -> bool { self.costs.iter().all(Costs::reliable) }
    pub(super) fn valid(&self) -> bool { self.reliable() && self.matched() }

    fn read(player: Player, name: &str, root: &Path) -> Result<Self> {
        Ok(Self::evaluate(player.matches()?,player.policy,player.batches,name,root)?.0)
    }

    pub(super) fn evaluate(fixture: Match, policy: &str, batches: u32, name: &str, root: &Path) -> Result<(Self,String)> {
        let (_,n)=fixture.panel.window(name).ok_or("unknown allocation window")?;
        let mut window=Self::default();
        let mut points=[0.;2];
        let digest=fixture.visit(name,root,|seed,me,report| {
            let end=report.outcome.ok_or("missing allocation outcome")?;
            let adjudicated=report.timing.adjudicate(end)?;
            for (i,side) in [me,me.foe()].into_iter().enumerate() {
                let j=side.index();
                window.costs[i].add(report.timing.costs[j]);
                window.work[i].add(&report.meters[j]);
                if let Some(request)=report.timing.first[j] {
                    println!("late seed={seed} challenger={me:?} side={side:?} first={request} costs={:?}",report.timing.costs[j]);
                }
            }
            points[0]+=award(end,me)?;
            points[1]+=award(adjudicated,me)?;
            if me==SideId::P2 {
                window.played.push(points[0]-1.);
                window.adjudicated.push(points[1]-1.);
                points=[0.;2];
            }
            Ok(())
        })?;
        if window.played.len()!=n || n==0 { return Err("missing allocation pair".into()); }
        println!("policy={} batches={} window={name} pairs={n} digest={digest} matched={} reliable={}",
            policy,batches,window.matched(),window.reliable());
        for (i,label) in ["candidate","parent"].into_iter().enumerate() {
            println!("{label} {:?} {:?} reliable={}",window.costs[i],window.work[i],window.costs[i].reliable());
        }
        Ok((window,digest))
    }

    fn compare(&self) -> (f64,bool) {
        let (a,x)=result("terminal",&self.played);
        let (b,y)=result("adjudicated",&self.adjudicated);
        (a.min(b), self.valid() && x>0.5 && y>0.5)
    }
}

fn better(incumbent: &mut Option<(Player,f64)>, player: Player, score: f64, eligible: bool) {
    if eligible && score>incumbent.map_or(0.5,|(_,s)|s) {
        *incumbent=Some((player,score));
    }
}

fn select(root: &Path) -> Result<Option<Player>> {
    let mut best=None;
    for policy in POLICIES {
        let path=root.join(policy);
        let original=Player {policy,batches:FOLLOW};
        Window::read(original,"smoke",&path)?;
        let costs=Window::read(original,"calibration",&path)?;
        let Some(player)=original.calibrate(&costs) else { continue; };
        if player!=original && !Window::read(player,"confirmation",&path)?.valid() { continue; }
        let training=Window::read(player,"selection",&path)?;
        let (score,_)=training.compare();
        better(&mut best,player,score,training.valid());
    }
    if let Some((winner,score))=best {
        println!("selected={} batches={} selection_score={score:.8}",winner.policy,winner.batches);
        Ok(Some(winner))
    } else {
        println!("selected=none");
        Ok(None)
    }
}

pub(super) fn run(args: &[String]) -> Result<()> {
    match args {
        [cmd,policy,batches,stage,block] if cmd=="play" => {
            let player=Player::parse(policy,batches)?;
            if matches!(stage.as_str(),"calibration"|"smoke") && player.batches!=FOLLOW {
                return Err("initial spending must use six fixed batches".into());
            }
            player.matches()?.collect(stage,block.parse()?)
        }
        [cmd,policy,batches,stage,dir] if cmd=="verify" => {
            let player=Player::parse(policy,batches)?;
            let window=Window::read(player,stage,dir.as_ref())?;
            if stage=="calibration" {
                println!("next={:?}",player.calibrate(&window));
            } else if !matches!(stage.as_str(),"smoke"|"confirmation") {
                window.compare();
            }
            if stage=="smoke" || window.valid() { Ok(()) } else { Err("allocation costs failed".into()) }
        }
        [cmd,dir] if cmd=="select" || cmd=="qualify" => {
            let root=Path::new(dir);
            let Some(player)=select(root)? else { return Err("no eligible child".into()); };
            if cmd=="select" { return Ok(()); }
            let mut passed=true;
            for name in ["a","b"] {
                let window=Window::read(player,name,&root.join(player.policy))?;
                let (_,ok)=window.compare();
                println!("window={name} passed={ok}");
                passed &= ok;
            }
            if passed { Ok(()) } else { Err("allocation qualification failed".into()) }
        }
        _ => Err(HELP.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(i: usize) -> Player { Player {policy:POLICIES[i],batches:FOLLOW} }

    #[test]
    fn never_select_from_unmatched_clocks_or_break_ties_in_favor_of_later_policies() {
        let mut best=None;
        better(&mut best,player(0),0.5,true);
        better(&mut best,player(1),0.7,false);
        assert!(best.is_none());
        better(&mut best,player(2),0.51,true);
        better(&mut best,player(3),0.51,true);
        assert_eq!(best,Some((player(2),0.51)));
        better(&mut best,player(5),0.53,true);
        assert_eq!(best,Some((player(5),0.53)));
    }

    #[test]
    fn adjust_from_cost_alone_at_most_once_and_keep_both_qualification_windows_separate() {
        let mut w=Window::default();
        w.costs.fill(Costs {cpu_ns:100,decisions:1,..Costs::default()});
        for (ns,batches) in [(94,7),(95,6),(105,6),(106,5)] {
            w.costs[0].cpu_ns=ns;
            let next=player(0).calibrate(&w).unwrap();
            assert_eq!(next.batches,batches);
            if batches!=6 { assert!(next.calibrate(&w).is_none()); }
        }
        w.costs[0].late=1;
        assert!(player(0).calibrate(&w).is_none());
        let panel=Panel::Allocation(player(0));
        assert_eq!(panel.block_range("a",63),Some(1058408416..1058408448));
        assert_eq!(panel.block_range("a",64),None);
        assert_eq!(panel.block_range("b",0),Some(1061683200..1061683232));
        assert!(Player::parse("fitted-replies","6").is_err());
        assert!(Player::parse("narrow-replies","8").is_err());
    }

    #[test]
    fn strength_alone_cannot_override_a_failed_adjudicated_score_or_reliability() {
        let mut window=Window::default();
        window.costs.fill(Costs {cpu_ns:100,decisions:999,..Costs::default()});
        window.played=vec![1.;2048];
        window.adjudicated=vec![0.;2048];
        assert_eq!(window.compare(),(0.5,false));
        window.adjudicated=vec![1.;2048];
        assert_eq!(window.compare(),(1.,true));
        window.costs[1].late=1;
        assert_eq!(window.compare(),(1.,false));
    }
}
