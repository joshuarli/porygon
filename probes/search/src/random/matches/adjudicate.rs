use super::{Agent,BASE,BattleRng,Block,Choice,Cost,FIT,Fnv1a,HEADER,HELP,LegalActions,Meter,
    Mutex,Path,Player,PlayerView,Pool,Result,Rule,Screen,SideId,Trace,VISITS,clock,elapsed,fs,
    generate,hex,interval,io,play,points,prior,reserve};
use super::super::guarded;
use crate::arena::deadline::{Costs,Game,TAG};
use porygon::Outcome;
use std::io::Write;

const WINDOWS: [(&str,u64,usize);13] = [
    ("smoke",1150156800,8),
    ("calibration",1153433600,128), ("calibration",1156710400,128), ("calibration",1159987200,128),
    ("confirmation",1163264000,128), ("confirmation",1166540800,128), ("confirmation",1169817600,128),
    ("trial",1173094400,4096), ("trial",1176371200,4096), ("trial",1179648000,4096),
    ("trial",1182924800,4096), ("trial",1186201600,4096), ("trial",1189478400,4096),
];
const THRESHOLD: f64 = 6400.;

struct Opponent<'a> {
    rival: &'a dyn Agent,
    attempts: Mutex<Vec<u64>>,
}

impl Agent for Opponent<'_> {
    fn name(&self) -> &str { self.rival.name() }

    fn decide(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let start=clock().ok()?;
        let choice=self.rival.decide(view,legal,rng)?;
        let ns=elapsed(start).ok()?;
        self.attempts.lock().ok()?.push(ns);
        Some(choice)
    }
}

fn charge(tape: &[play::Action], me: SideId, ours: impl Iterator<Item=u64>, theirs: &[u64]) -> Result<Game> {
    let mut game=Game::default();
    let mut other=theirs.iter().copied();
    let mut own=ours;
    let mut pending=None;
    let mut ns=0u64;
    for a in tape {
        let key=(a.request,a.side);
        if pending.is_some_and(|previous|previous!=key) { return Err("unresolved refusal".into()); }
        let cost=if a.side==me { own.next() } else { other.next() };
        ns=ns.checked_add(cost.ok_or("missing attempt")?).ok_or("overflow in attempt CPU")?;
        if a.accepted {
            game.record(a.request,a.side,ns)?;
            pending=None;
            ns=0;
        } else { pending=Some(key); }
    }
    if pending.is_some() || own.next().is_some() || other.next().is_some() {
        return Err("unmatched decision clocks".into());
    }
    Ok(game)
}

fn score(outcome: Outcome, me: SideId) -> Result<usize> {
    match outcome {
        Outcome::P1 => Ok(usize::from(me==SideId::P1)*2),
        Outcome::P2 => Ok(usize::from(me==SideId::P2)*2),
        Outcome::Draw => Ok(1),
        Outcome::Aborted => Err("incomplete Random Battle".into()),
    }
}

impl super::Endpoint {
    fn compare(&self, label:&str, n:usize) -> bool {
        let mut passed=true;
        println!("{label} half_points={:?}",self.scores);
        for i in [BASE,VISITS] {
            let gain=(self.scores[FIT] as f64-self.scores[i] as f64)/(4*n) as f64;
            let hist=&self.hist[i];
            let lower=interval::lower_at(hist,THRESHOLD);
            println!("{label} vs={i} gain={gain:.8} lower={lower:.8} hist={hist:?}");
            passed &= lower>0.;
        }
        passed
    }
}

#[derive(Default)]
struct Window {
    work: Cost,
    clocks: [[Costs;2];3],
    meters: [Meter;3],
    terminal: super::Endpoint,
    adjudicated: super::Endpoint,
}

impl Window {
    fn identity(screen:&Screen<Pool>, rival:&dyn Agent) -> String {
        let mut h=Fnv1a::new();
        h.write(screen.label(rival).as_bytes());
        h.write(include_bytes!("../matches.rs"));
        h.write(include_bytes!("adjudicate.rs"));
        h.write(include_bytes!("../../../../../crates/porygon/examples/arena/deadline.rs"));
        h.write(TAG.as_bytes());
        h.write(&(screen.bank.teams.len() as u64).to_le_bytes());
        hex(&h.digest())
    }

    fn header(screen:&Screen<Pool>, rival:&dyn Agent, b:Block) -> String {
        format!("gen9randombattle-match-2\t{}\t{}\t{}\t{}\t{}\t{}\n{HEADER}\trival_ns\tadjusted\tdigest\n",
            Self::identity(screen,rival),rival.name(),b.start,b.pairs,screen.visits.name(),screen.fit.name())
    }

    fn game(&mut self, screen:&Screen<Pool>, rival:&dyn Agent, teams:&[super::Team;2],
            draw:u64, me:SideId, id:usize, line:Option<&str>) -> Result<(usize,usize)> {
        let search=[None,Some(&screen.visits),Some(&screen.fit)][id];
        let player=Player { rule:Rule::Adjudicate,screen,search,trace:Mutex::new(Trace::new(line)?) };
        let opponent=Opponent { rival,attempts:Mutex::default() };
        let mut agents=[&opponent as &dyn Agent;2];
        agents[me.index()]=&player;
        let (battle,tape)=play::verified_actions(teams,draw,agents,agents)?;
        let trace=player.trace.into_inner().map_err(|_|"lost player trace")?;
        let other=match line {
            None => opponent.attempts.into_inner().map_err(|_|"lost opponent clock")?,
            Some(row) => row.split('\t').nth(9).ok_or("missing opponent clock")?
                .split(',').map(|s|s.parse::<u64>()).collect::<std::result::Result<Vec<_>,_>>()
                .map_err(|_|"bad opponent clock")?,
        };
        let game=charge(&tape,me,trace.played.iter().map(|s|s.cpu),&other)?;
        let terminal=match battle.result.winner {
            None => Outcome::Draw, Some(SideId::P1) => Outcome::P1, Some(SideId::P2) => Outcome::P2,
        };
        let played=usize::from(points(&battle,me));
        let adjusted=score(game.adjudicate(terminal)?,me)?;
        let charges=other.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        let row=format!("{draw}\t{me:?}\t{id}\t{played}\t{}\t{}\t{}\t{}\t{}\t{charges}\t{adjusted}",
            battle.decisions,battle.refused,hex(&battle.digest),hex(&trace.states.digest()),trace.actions());
        let mut digest=Fnv1a::new();
        digest.write(row.as_bytes());
        let output=format!("{row}\t{}",hex(&digest.digest()));
        match line {
            Some(text) if text!=output => return Err("decision or clock replay mismatch".into()),
            Some(_) if game.first!=[None;2] => println!("draw={draw} seat={me:?} player={id} first_late={:?}",game.first),
            None => println!("{output}"),
            _ => (),
        }
        self.work.add(&battle);
        self.meters[id].record(&trace);
        self.clocks[id][0].add(game.costs[me.index()]);
        self.clocks[id][1].add(game.costs[1-me.index()]);
        Ok((played,adjusted))
    }

    fn block(&mut self, screen:&Screen<Pool>, b:Block, saved:Option<&str>) -> Result<()> {
        let rival=screen.opponent(b.window);
        let header=Self::header(screen,rival,b);
        let mut rows=match saved {
            Some(text) => Some(text.strip_prefix(&header).ok_or("changed deadline panel")?.split_terminator('\n')),
            None => { print!("{header}"); None },
        };
        for draw in b.start..b.start+b.pairs as u64 {
            let teams=[generate(&screen.source,2*draw)?,generate(&screen.source,2*draw+1)?];
            let mut played=[0;3];
            let mut adjusted=[0;3];
            for me in SideId::BOTH {
                for id in super::order(draw,me) {
                    let line=match &mut rows { None => None, Some(it) => Some(it.next().ok_or("short block")?) };
                    let (p,a)=self.game(screen,rival,&teams,draw,me,id,line)
                        .map_err(|e|format!("draw {draw} {me:?} player {id}: {e}"))?;
                    played[id]+=p;
                    adjusted[id]+=a;
                }
            }
            self.terminal.add(played);
            self.adjudicated.add(adjusted);
        }
        if rows.is_some_and(|mut it|it.next().is_some()) { return Err("trailing games".into()); }
        Ok(())
    }

    fn report(&self, rival:&str, start:u64, n:usize, trial:bool) -> (bool,bool) {
        let reliable=self.clocks.iter().flatten().all(Costs::reliable);
        let matched=self.clocks[FIT][0].matched(&self.clocks[VISITS][0]);
        let covered=self.meters[VISITS..].iter().all(Meter::covered);
        println!("{rival} start={start} pairs={n} reliable={reliable} matched={matched} covered={covered} {:?}",self.work);
        for (id,[actor,opponent]) in self.clocks.iter().enumerate() {
            println!("player={id} actor={actor:?} opponent={opponent:?} {:?}",self.meters[id]);
        }
        let mut passed=reliable;
        if trial {
            passed &= covered;
            passed &= self.terminal.compare("terminal",n);
            passed &= self.adjudicated.compare("adjudicated",n);
        }
        (passed,matched)
    }
}

fn screen(batches:&str) -> Result<Screen<Pool>> {
    let mut screen=Screen::full(batches,prior::COUNT)?;
    screen.fit=guarded(&format!("guarded-narrow-replies:{batches}"))?;
    Ok(screen)
}

fn permitted(stage:&str) -> Result<&'static [&'static str]> {
    match stage {
        "smoke" | "calibration" => Ok(&["6"]),
        "confirmation" => Ok(&["5","7"]),
        "trial" => Ok(&["5","6","7"]),
        _ => Err(HELP.into()),
    }
}

fn register() -> Result<()> {
    reserve(&WINDOWS)?;
    let mut panel=screen("6")?;
    println!("stage\tfirst\tpairs\tblock\tbatches\tid\trival\tvisits\tchallenger");
    for (window,(stage,first,pairs)) in WINDOWS.into_iter().enumerate() {
        let block=super::schedule(&WINDOWS,stage).find(|b|b.window==window).ok_or("empty schedule")?;
        for &n in permitted(stage)? {
            panel.fit=guarded(&format!("guarded-narrow-replies:{n}"))?;
            let rival=panel.opponent(window);
            println!("{stage}\t{first}\t{pairs}\t{}\t{n}\t{}\t{}\t{}\t{}",block.pairs,
                Window::identity(&panel,rival),rival.name(),panel.visits.name(),panel.fit.name());
        }
    }
    io::stdout().flush().map_err(|e|e.to_string())
}

fn verify(root:&Path, stage:&str, panel:&mut Screen<Pool>, batches:&str) -> Result<Option<&'static str>> {
    let dir=root.join(stage);
    let count=fs::read_dir(&dir).map_err(|e|format!("{}: {e}",dir.display()))?
        .collect::<std::io::Result<Vec<_>>>().map_err(|e|e.to_string())?.len();
    if count!=super::schedule(&WINDOWS,stage).count() { return Err("wrong block count".into()); }
    panel.fit=guarded(&format!("guarded-narrow-replies:{batches}"))?;
    let mut stats=Window::default();
    let (mut eligible,mut matched)=(true,true);
    let (mut candidate,mut control)=(0u128,0u128);
    for (i,b) in super::schedule(&WINDOWS,stage).enumerate() {
        let path=dir.join(format!("{i:03}.tsv"));
        let saved=fs::read_to_string(&path).map_err(|e|format!("{}: {e}",path.display()))?;
        stats.block(panel,b,Some(&saved))?;
        let (_,first,n)=WINDOWS[b.window];
        if b.start+b.pairs as u64==first+n as u64 {
            let (passed,ok)=stats.report(panel.opponent(b.window).name(),first,n,stage=="trial");
            eligible &= passed;
            matched &= ok;
            candidate+=stats.clocks[FIT][0].cpu_ns;
            control+=stats.clocks[VISITS][0].cpu_ns;
            stats=Window::default();
        }
    }
    if stage=="smoke" { return Ok(None); }
    if !eligible { return Err(format!("failed {stage} eligibility")); }
    if matched { return Ok(None); }
    if stage=="calibration" && candidate!=control {
        return Ok(Some(if candidate>control { "5" } else { "7" }));
    }
    Err(format!("unmatched {stage} spending"))
}

pub(super) fn run(args:&[String]) -> Result<()> {
    if matches!(args,[cmd] if cmd=="reserve") { return register(); }
    let [cmd,stage,batches,target]=args else { return Err(HELP.into()); };
    if !permitted(stage)?.contains(&batches.as_str()) { return Err(HELP.into()); }
    if cmd=="play" {
        let b=super::schedule(&WINDOWS,stage).nth(target.parse().map_err(|_|HELP)?).ok_or(HELP)?;
        Window::default().block(&screen(batches)?,b,None)?;
        return io::stdout().flush().map_err(|e|e.to_string());
    }
    if cmd!="verify" { return Err(HELP.into()); }
    let root=Path::new(target);
    let mut panel=screen("6")?;
    verify(root,"smoke",&mut panel,"6")?;
    if stage=="smoke" { return Ok(()); }
    let adjust=verify(root,"calibration",&mut panel,"6")?;
    if stage=="calibration" {
        if let Some(n)=adjust {
            println!("confirm_batches={n}");
            return Err("calibration requires confirmation".into());
        }
        return Ok(());
    }
    if batches!=adjust.unwrap_or("6") { return Err("budget differs from calibration".into()); }
    if adjust.is_some() {
        verify(root,"confirmation",&mut panel,batches)?;
        if stage=="confirmation" { return Ok(()); }
    } else if root.join("confirmation").exists() {
        return Err("unexpected confirmation".into());
    }
    verify(root,"trial",&mut panel,batches)?;
    Ok(())
}

#[test]
fn refused_work_accumulates_and_clocks_follow_both_seats() {
    use SideId::{P1,P2};
    let step=|request,side,accepted|play::Action { request,side,accepted,choice:Choice::single(pikapro::SlotAction::Switch(1)) };
    let tape=[step(1,P1,false),step(1,P1,true),step(1,P2,true),step(2,P2,true)];
    let audit=charge(&tape,P2,[250_000_000,251_000_000].into_iter(),&[85_000_000,165_000_001]).unwrap();
    assert_eq!(audit.first,[Some(1),Some(2)]);
    assert_eq!(audit.costs[0].decisions,1);
    assert_eq!(audit.costs[1].cpu_ns,501_000_000);
    assert_eq!(audit.adjudicate(Outcome::P1).unwrap(),Outcome::P2);
    let tie=charge(&tape,P1,[200_000_000,200_000_000].into_iter(),&[250_000_001,1]).unwrap();
    assert_eq!(tie.adjudicate(Outcome::P2).unwrap(),Outcome::Draw);
    assert!(charge(&tape,P1,[1].into_iter(),&[2,3]).is_err());
    assert!(charge(&tape,P2,[1,2].into_iter(),&[u64::MAX,1]).is_err());
    assert!(charge(&tape,P2,[1,2].into_iter(),&[1,2,3]).is_err());
    assert!(charge(&[tape[0],tape[2]],P2,[1].into_iter(),&[1]).is_err());
    let late=super::Step::parse("Searched:0:100:250000001").unwrap();
    assert!(!late.valid(Rule::Strict));
    assert!(late.valid(Rule::Adjudicate));
}

#[test]
fn require_same_paired_advantage_at_both_endpoints() {
    let mut trial=Window::default();
    for costs in trial.clocks.iter_mut().flatten() {
        *costs=Costs { decisions:1000,cpu_ns:1000,late:1,..Costs::default() };
    }
    for meter in &mut trial.meters[1..] { meter.searched=9; meter.empty=1; }
    for _ in 0..4096 {
        trial.terminal.add([1,1,4]);
        trial.adjudicated.add([1,4,4]);
    }
    let gates=|x:&Window|x.report("rival",1,4096,true);
    assert_eq!(gates(&trial),(false,true));
    trial.adjudicated=trial.terminal.clone();
    assert_eq!(gates(&trial),(true,true));
    trial.clocks[FIT][0].cpu_ns=1051;
    assert_eq!(gates(&trial),(true,false));
    trial.clocks[BASE][1].late=2;
    assert_eq!(gates(&trial),(false,false));
    assert_eq!(super::schedule(&WINDOWS,"trial").count(),384);
}
