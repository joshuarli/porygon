use super::{Agent, Fnv1a, Manifest, Projection, Result, SideId, TEACHER,
    Teams, continuations, fit, hex, record, replies};
use crate::intervention::lower_at;
use porygon::Outcome;
use std::{fmt::Write,fs,io::Write as _,ops::Range,path::Path};

#[path = "../../../../crates/porygon/examples/arena/series.rs"]
pub(super) mod schedule;
use schedule::{SERIES,SAMPLED,REFIT,MASKED,CHOICES};

mod contest;
mod tuning;
pub(super) const SIZE: usize = 32;
pub(super) const FOLLOW: u32 = 6;

#[derive(Default,Debug)]
pub(super) struct Meter {
    pub(super) ns: u64,
    pub(super) peak: u64,
    pub(super) calls: usize,
    pub(super) samples: usize,
    pub(super) iterations: u64,
    pub(super) partial: usize,
    pub(super) forced: usize,
    pub(super) fallback: usize,
}

impl Meter {
    pub(super) fn add(&mut self,other: &Self) {
        self.ns += other.ns;
        self.peak = self.peak.max(other.peak);
        self.calls += other.calls;
        self.samples += other.samples;
        self.iterations += other.iterations;
        self.partial += other.partial;
        self.forced += other.forced;
        self.fallback += other.fallback;
    }
}

#[derive(Clone,Copy)]
enum Panel { Original, Sampled, Refit, Masked, Choices, Allocation(contest::Player), Tuning(tuning::Corner) }

impl Panel {
    fn duel(self) -> Option<(&'static str,u32)> {
        match self {
            Self::Original => None,
            Self::Sampled => Some(("sampled-replies",6)),
            Self::Refit => Some(("refit-replies",6)),
            Self::Masked => Some(("masked-replies",3)),
            Self::Choices => Some(("choice-replies",6)),
            Self::Allocation(player) => Some((player.policy,player.batches)),
            Self::Tuning(_) => Some(("fitted-replies",FOLLOW)),
        }
    }

    fn window(self,name: &str) -> Option<(u64,usize)> {
        let windows = match self {
            Self::Original => &SERIES[..5],
            Self::Sampled => &SAMPLED[..],
            Self::Refit => &REFIT[..],
            Self::Masked => &MASKED[..],
            Self::Choices => &CHOICES[..],
            Self::Tuning(corner) => return corner.window(name),
            Self::Allocation(player) => player.windows(),
        };
        windows.iter().find(|item| item.0==name).map(|item| (item.1,item.2))
    }

    fn block_range(self,name: &str,block: usize) -> Option<Range<u64>> {
        let (first,n) = self.window(name)?;
        let offset = block.checked_mul(SIZE)?;
        if offset>=n { return None; }
        Some(first+offset as u64..first+n.min(offset+SIZE) as u64)
    }
}

struct Match {
    panel: Panel,
    source: Teams,
    filter: Projection,
    teacher: Projection,
    seats: [Manifest;2],
}

impl Match {
    fn new(panel: Panel) -> Result<Self> {
        let (mut filter,teacher) = match panel.duel() {
            None => (replies::live::engine(&format!("fitted-replies:{FOLLOW}"))?,Projection::new(TEACHER)?),
            Some((policy,batches)) => (
                replies::live::guarded(&format!("guarded-{policy}:{batches}"))?,
                replies::live::guarded(&format!("guarded-fitted-replies:{FOLLOW}"))?,
            ),
        };
        let mut id = Fnv1a::new();
        id.write(include_bytes!("../distill.rs"));
        id.write(include_bytes!("series.rs"));
        id.write(include_bytes!("fit.rs"));
        id.write(include_bytes!("../../../../crates/porygon/examples/arena/series.rs"));
        if let Panel::Tuning(corner) = panel {
            replies::live::shift(&mut filter,corner.settings())?;
            id.write(include_bytes!("series/tuning.rs"));
        }
        if matches!(panel,Panel::Allocation(_) | Panel::Tuning(_)) {
            id.write(include_bytes!("series/contest.rs"));
            id.write(include_bytes!("../../../../crates/porygon/examples/arena/deadline.rs"));
        }
        let seats = SideId::BOTH.map(|me| Manifest::gen9ou("pikapro-teams:sets",
            format!("direct-{}-{}-{}-{me:?}",hex(&id.digest()),filter.name(),teacher.name())));
        Ok(Self { panel,source:Teams::gen9ou_sets()?,filter,teacher,seats })
    }

    fn replay(&self, seed: u64, me: SideId, line: &str) -> Result<fit::Report> {
        let teams = continuations::matchup(&self.source,seed)?;
        let purpose = match self.panel.duel() {
            None => fit::Purpose::Series(me),
            Some((_,n)) => {
                let batches = SideId::BOTH.map(|side| if me==side { n } else { FOLLOW });
                if matches!(self.panel,Panel::Allocation(_) | Panel::Tuning(_)) {
                    let weight = self.filter.replies.as_ref().ok_or("missing candidate filter")?.follow_weight;
                    let weights = SideId::BOTH.map(|side| if me==side { weight } else { 3. });
                    let retry=if matches!(self.panel,Panel::Allocation(p) if p.direct()) { [FOLLOW;2] } else { batches };
                    fit::Purpose::Contest {batches,retry,weights}
                } else { fit::Purpose::Duel(batches) }
            }
        };
        let report = fit::replay(&self.seats[me.index()],teams,seed,line,purpose)?;
        if report.meters.iter().any(|m| m.ns==0) { return Err("missing player CPU".into()); }
        Ok(report)
    }

    fn play(&self,seed: u64,me: SideId) -> Result<String> {
        let players = SideId::BOTH.map(|side| if me==side { &self.filter } else { &self.teacher });
        let line = record(&self.seats[me.index()],players,continuations::matchup(&self.source,seed)?,seed)?;
        self.replay(seed,me,&line)?;
        Ok(line)
    }

    fn collect(&self, name: &str,block: usize) -> Result<()> {
        let mut output = String::new();
        for seed in self.panel.block_range(name,block).ok_or("invalid direct block")? {
            for me in SideId::BOTH { writeln!(output,"{}",self.play(seed,me)?)?; }
        }
        std::io::stdout().lock().write_all(output.as_bytes())?;
        Ok(())
    }

    fn visit(&self,name: &str,root: &Path,mut observe: impl FnMut(u64,SideId,fit::Report) -> Result<()>) -> Result<String> {
        let (_,n) = self.panel.window(name).ok_or("unknown direct window")?;
        let mut id = Fnv1a::new();
        for block in 0..n.div_ceil(SIZE) {
            let text = fs::read_to_string(root.join(format!("{name}-{block:02}.tsv")))?;
            id.write(text.as_bytes());
            let mut lines = text.lines();
            for seed in self.panel.block_range(name,block).ok_or("invalid direct window")? {
                for me in SideId::BOTH {
                    observe(seed,me,self.replay(seed,me,lines.next().ok_or("missing seat")?)?)?;
                }
            }
            if lines.next().is_some() { return Err("extra direct game".into()); }
        }
        Ok(hex(&id.digest()))
    }

    fn verify(&self,name: &str,root: &Path,trial: bool) -> Result<bool> {
        let (_,n) = self.panel.window(name).ok_or("unknown direct window")?;
        let mut scores = Vec::with_capacity(n);
        let mut fit = Meter::default();
        let mut base = Meter::default();
        let mut points=0.;
        let digest=self.visit(name,root,|_,me,report| {
            fit.add(&report.meters[me.index()]);
            base.add(&report.meters[me.foe().index()]);
            points+=award(report.outcome.ok_or("missing outcome")?,me)?;
            if me==SideId::P2 { scores.push(points-1.); points=0.; }
            Ok(())
        })?;
        if scores.len()!=n { return Err("invalid direct count".into()); }
        let matched = matched(fit.ns,base.ns);
        println!("{name} pairs={n} digest={digest} matched={matched}\nfit {fit:?}\nbase {base:?}");
        if !trial { return Ok(name=="smoke" || matched); }
        let threshold = match self.panel {
            Panel::Original => 200.,
            Panel::Sampled => 400.,
            Panel::Refit | Panel::Masked | Panel::Choices => 1600.,
            Panel::Allocation(_) | Panel::Tuning(_) => return Err("expected adjudicated contest".into()),
        };
        let low = (1.+lower_at(&scores,threshold))/2.;
        let points = scores.iter().sum::<f64>()+n as f64;
        let mut histogram = [0;5];
        for score in scores { histogram[((1.+score)*2.) as usize] += 1; }
        println!("points={points} score={:.8} lower={low:.8} hist={histogram:?}",points/(2*n) as f64);
        Ok(matched && low>0.5)
    }
}

fn award(outcome: Outcome, me: SideId) -> Result<f64> {
    Ok(match outcome {
        Outcome::P1 => f64::from(me==SideId::P1),
        Outcome::P2 => f64::from(me==SideId::P2),
        Outcome::Draw => 0.5,
        Outcome::Aborted => return Err("incomplete game".into()),
    })
}

fn matched(fit: u64,base: u64) -> bool {
    let reference = u128::from(base);
    reference>0 && (95*reference..=105*reference).contains(&(100*u128::from(fit)))
}

pub(super) fn run(args: &[String]) -> Result<()> {
    let (panel,args) = match args {
        [kind,rest @ ..] if kind=="allocate" => return contest::run(rest),
        [kind,rest @ ..] if kind=="tune" => return tuning::run(rest),
        [kind,rest @ ..] if kind=="sampled" => (Panel::Sampled,rest),
        [kind,rest @ ..] if kind=="refit" => (Panel::Refit,rest),
        [kind,rest @ ..] if kind=="masked" => (Panel::Masked,rest),
        [kind,rest @ ..] if kind=="choices" => (Panel::Choices,rest),
        _ => (Panel::Original,args),
    };
    let [cmd,name,argument] = args else { return Err(super::HELP.into()) };
    match cmd.as_str() {
        "play" => Match::new(panel)?.collect(name,argument.parse()?),
        "verify" => {
            let root = Path::new(argument);
            let game = Match::new(panel)?;
            let passed = match name.as_str() {
                "trial" => game.verify("a",root,true)? & game.verify("b",root,true)?,
                "smoke"|"calibration"|"confirmation" => game.verify(name,root,false)?,
                _ => return Err(super::HELP.into()),
            };
            if !passed { return Err("direct gate failed".into()); }
            Ok(())
        }
        _ => Err(super::HELP.into()),
    }
}

#[test]
fn direct_blocks_do_not_cross_windows_or_enter_training() {
    let block_range = |name,index| Panel::Original.block_range(name,index);
    assert_eq!(Panel::Sampled.block_range("smoke",0),Some(907673600..907673604));
    assert_eq!(Panel::Sampled.block_range("b",31),Some(920781792..920781824));
    for panel in [Panel::Sampled,Panel::Refit,Panel::Masked,Panel::Choices] {
        for name in ["train","test"] { assert!(panel.block_range(name,0).is_none()); }
        for name in ["a","b"] { assert!(panel.block_range(name,32).is_none()); }
    }
    assert_eq!(Panel::Refit.block_range("a",0),Some(933888000..933888032));
    assert_eq!(Panel::Masked.block_range("b",31),Some(953549792..953549824));
    assert_eq!(Panel::Choices.block_range("b",31),Some(1012532192..1012532224));
    assert_eq!(block_range("smoke",0),Some(809369600..809369604));
    assert!(block_range("calibration",8).is_none());
    assert_eq!(block_range("a",31),Some(819200992..819201024));
    assert!(block_range("b",usize::MAX).is_none());
    assert!(block_range("train",0).is_none());
    assert!(block_range("test",0).is_none());
    assert!(matched(105,100) && matched(95,100));
    assert!(!matched(94,100) && !matched(106,100) && !matched(0,0));
}
