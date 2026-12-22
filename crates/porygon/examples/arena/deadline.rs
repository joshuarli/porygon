use pikapro::SideId;
use porygon::Outcome;
use std::cmp::Ordering;

const MAX_NS: u64 = 250_000_000;
pub(crate) const HEADER: &str = "seed\tchallenger\trequest\tside\tcpu_ns";
pub(crate) const TAG: &str = "adjudicate-250000000ns";

#[derive(Clone,Copy,Default,Debug,PartialEq,Eq)]
pub(crate) struct Costs {
    pub(crate) decisions: u64,
    pub(crate) cpu_ns: u128,
    pub(crate) peak_ns: u64,
    pub(crate) late: u64,
    pub(crate) affected: u64,
}

impl Costs {
    pub(crate) fn add(&mut self, next: Self) {
        self.decisions+=next.decisions;
        self.cpu_ns+=next.cpu_ns;
        self.peak_ns=self.peak_ns.max(next.peak_ns);
        self.late+=next.late;
        self.affected+=next.affected;
    }

    pub(crate) fn reliable(&self) -> bool {
        self.decisions>0 && self.cpu_ns>0 && self.late<=self.decisions/1000
    }

    pub(crate) fn matched(&self, other: &Self) -> bool {
        other.cpu_ns>0 && (95*other.cpu_ns..=105*other.cpu_ns).contains(&(100*self.cpu_ns))
    }
}

#[derive(Default,Debug)]
pub(crate) struct Game {
    previous: [u32;2],
    pub(crate) first: [Option<u32>;2],
    pub(crate) costs: [Costs;2],
}

impl Game {
    pub(crate) fn record(&mut self, request: u32, side: SideId, ns: u64) -> Result<(),String> {
        let i=side.index();
        if request<=self.previous[i] { return Err("duplicate or unordered request time".into()); }
        self.previous[i]=request;
        let cost=&mut self.costs[i];
        cost.decisions+=1;
        cost.cpu_ns+=u128::from(ns);
        cost.peak_ns=cost.peak_ns.max(ns);
        if ns>MAX_NS {
            cost.late+=1;
            cost.affected=1;
            self.first[i].get_or_insert(request);
        }
        Ok(())
    }

    pub(crate) fn adjudicate(&self, terminal: Outcome) -> Result<Outcome,String> {
        if terminal==Outcome::Aborted || self.costs.iter().any(|c|c.cpu_ns==0) {
            return Err("incomplete game or absent player work".into());
        }
        Ok(match self.first {
            [None,None] => terminal,
            [Some(_),None] => Outcome::P2,
            [None,Some(_)] => Outcome::P1,
            [Some(a),Some(b)] => match a.cmp(&b) {
                Ordering::Equal => Outcome::Draw,
                Ordering::Less => Outcome::P2,
                Ordering::Greater => Outcome::P1,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SideId::{P1,P2};

    #[test]
    fn charge_every_decision_and_adjudicate_the_first_late_request() {
        for (a,b,expected) in [(1,2,Outcome::P2),(2,1,Outcome::P1),(2,2,Outcome::Draw)] {
            let mut game=Game::default();
            game.record(b,P2,MAX_NS+1).unwrap();
            game.record(a,P1,MAX_NS+2).unwrap();
            game.record(3,P1,MAX_NS*2).unwrap();
            game.record(5,P2,MAX_NS).unwrap();
            assert_eq!(game.adjudicate(Outcome::P1).unwrap(),expected);
            assert_eq!(game.first,[Some(a),Some(b)]);
            assert_eq!(game.costs[0].cpu_ns,u128::from(MAX_NS*3+2));
            assert_eq!(game.costs[0].late,2);
            assert_eq!(game.costs[0].affected,1);
            assert_eq!(game.costs[1].late,1);
            assert_eq!(game.costs[1].peak_ns,MAX_NS+1);
            assert!(game.adjudicate(Outcome::Aborted).is_err());
        }
    }

    #[test]
    fn only_completed_games_with_two_charged_seats_are_admissible() {
        let mut game=Game::default();
        assert!(game.record(0,P1,1).is_err());
        game.record(1,P1,MAX_NS).unwrap();
        assert!(game.adjudicate(Outcome::P2).is_err());
        game.record(1,P2,0).unwrap();
        assert!(game.adjudicate(Outcome::P2).is_err());
        game.record(2,P2,MAX_NS).unwrap();
        assert!(game.record(2,P2,1).is_err());
        assert_eq!(game.adjudicate(Outcome::P2).unwrap(),Outcome::P2);
        game.record(3,P2,MAX_NS+1).unwrap();
        assert_eq!(game.adjudicate(Outcome::P2).unwrap(),Outcome::P1);
        let mut swapped=Game::default();
        swapped.record(2,P2,MAX_NS).unwrap();
        swapped.record(3,P1,MAX_NS+1).unwrap();
        assert_eq!(swapped.adjudicate(Outcome::P1).unwrap(),Outcome::P2);
    }

    #[test]
    fn keep_the_deadline_rate_separate_from_aggregate_spending() {
        let mut c=Costs { decisions:999,cpu_ns:100,late:1,..Costs::default() };
        assert!(!c.reliable());
        c.decisions=1000;
        assert!(c.reliable());
        for n in [94,95,105,106] {
            let mut a=Costs { cpu_ns:n,..c };
            assert_eq!(a.matched(&c),(95..=105).contains(&n));
            a.add(c);
            assert!(a.reliable());
            assert_eq!(a.late,2);
        }
        assert!(!Costs::default().matched(&Costs::default()));
    }
}
