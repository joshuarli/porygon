use super::{BattleRng,Choice,Decision,Format,Game,Outcome,Path,Result,Scenario,SideId,Stream,
            batch::Oracle,fs,hex,interrupt,simple,stream_seed};
use pikapro::{LegalActions,Team};
use pikapro_conformance::random_teams::{SeedKind,seed};
use pikapro_protocol::format_choice;
use pikapro_teams::TeamGenerator;
use pikapro_view::{PlayerView,PublicTracker};
use porygon::{agent::Agent,contract::{rng_for,splitmix64},engine::MAX_REQUESTS,
              exchange::Exchange,student::Student};
use std::{fmt::Write,sync::Mutex};

#[allow(dead_code,reason="The oracle shares the Random Battle runner without its opening experiments")]
#[path = "../../../../crates/porygon/examples/random/play.rs"]
mod play;
#[allow(dead_code,reason="The oracle needs team generation and opening requests only")]
#[path = "../../../../crates/porygon/examples/random/prior.rs"]
mod prior;
#[cfg(test)]
use prior::{generate,generator};

const HEADER: &str = "draw\tseat\tplayer\tpoints\tdecisions\trefused\ttape\tstates\tchoices";
const VISITS: &str = "projection-PacedVisits(11)-c772f0bc16c465304336da00c5ad2644cc3f3b6cf9bb2338fee8d626bb32a50a-guarded";
const FIT: &str = "projection-PacedVisits(10)-c772f0bc16c465304336da00c5ad2644cc3f3b6cf9bb2338fee8d626bb32a50a-fitted-replies-6-a3a1f516ee0c15d29bfe4bede84382fb5cf65330445618ca443333bb89eae62a-guarded";
const OUTPUT: &str = "draw\tseat\tplayer\ttape\tdraws\trequests\tchoices\tmoves\ttrapped\tmaybe_trapped\tlocked\trecharge\treviving\ttera\treplace\tswitch_accepted\tswitch_trapped\trival\trival_accepted\trival_trapped\tprobes";

struct Panel {
    start: u64,
    pairs: u64,
    base: Exchange,
    rival: Box<dyn Agent>,
    registered: Option<(&'static str,&'static str)>,
}

const TABLE: &str=include_str!("../../evidence/random/narrow-windows.tsv");
const TIMED_HEADER: &str="draw\tseat\tplayer\tpoints\tdecisions\trefused\ttape\tstates\tchoices\trival_ns\tadjusted\tdigest";

impl Panel {
    fn registered(start:u64, pairs:u64, id:&str, name:&str, visits:&str, child:&str) -> Result<Self> {
        for line in TABLE.lines().skip(1) {
            let fields=line.split('\t').collect::<Vec<_>>();
            let [_,first,count,size,_,identity,rival,control,model]=fields.as_slice() else {
                return Err("invalid Random Battle registration".into());
            };
            if (*identity,*rival,*control,*model)!=(id,name,visits,child) { continue; }
            let number=|x:&str|x.parse::<u64>().map_err(|_|"invalid registered range");
            let Some(offset)=start.checked_sub(number(first)?) else { continue; };
            if pairs==0 || pairs!=number(size)? || !offset.is_multiple_of(pairs) ||
                offset.checked_add(pairs).ok_or("draw overflow")?>number(count)? { continue; }
            let base=Exchange::decode(include_str!("../../../../crates/porygon/tests/fixtures/exchange48.txt"))?;
            let rival:Box<dyn Agent>=if name==simple::Simple.name() {
                Box::new(simple::Simple)
            } else if name==base.name() {
                Box::new(Exchange::decode(include_str!("../../../../crates/porygon/tests/fixtures/exchange48.txt"))?)
            } else {
                Box::new(Student::decode(include_str!("../../../../crates/porygon/tests/fixtures/student32.txt"))?)
            };
            if rival.name()!=name { return Err("unrecognized registered rival".into()); }
            return Ok(Self {start,pairs,base,rival,registered:Some((control,model))});
        }
        Err("unregistered Random Battle window or policy".into())
    }

    fn parse(line: &str) -> Result<Self> {
        let parts = line.split('\t').collect::<Vec<_>>();
        if let ["gen9randombattle-match-2",id,name,start,pairs,visits,child]=parts.as_slice() {
            return Self::registered(start.parse().map_err(|_|"bad first draw")?,
                pairs.parse().map_err(|_|"bad pair count")?,id,name,visits,child);
        }
        let ["gen9randombattle-match-1",id,name,start,pairs] = parts.as_slice() else {
            return Err("unknown random match version".into());
        };
        let start = start.parse::<u64>().map_err(|_|"bad first draw")?;
        let pairs = pairs.parse::<u64>().map_err(|_|"bad pair count")?;
        let base = || Exchange::decode(include_str!("../../../../crates/porygon/tests/fixtures/exchange48.txt"));
        let (index,rival): (u64,Box<dyn Agent>) = match *id {
            "4c081b2837f565cedda0bf6c5fbce1234db76eef7eca338103190d8d0afa9d90" => (0,Box::new(simple::Simple)),
            "22cac0aef8cd768acd66cfc779d8b5c1066640cc200a7ccf88bb9ad9bb6d6749" => (1,Box::new(base()?)),
            "ba367b31933acf7a80c1c063783ffc2f1c0b69d36636e039e615542e72398a10" =>
                (2,Box::new(Student::decode(include_str!("../../../../crates/porygon/tests/fixtures/student32.txt"))?)),
            _ => return Err("unknown frozen search identity".into()),
        };
        let scheduled = match pairs {
            8 => start==956825600 && index==1,
            128 => start==960102400+3276800*index,
            64 => [979763200,989593600].into_iter().any(|first| {
                let lower = first+3276800*index;
                (lower..lower+2048).contains(&start) && (start-lower).is_multiple_of(64)
            }),
            _ => false,
        };
        if !scheduled || *name!=rival.name() { return Err("wrong opponent or Random Battle window".into()); }
        Ok(Self { start,pairs,base:base()?,rival,registered:None })
    }
}

struct Recorded<'a> {
    name: &'a str,
    indices: Mutex<std::vec::IntoIter<usize>>,
}

impl Agent for Recorded<'_> {
    fn name(&self) -> &str { self.name }
    fn decide(&self, _: &PlayerView<'_>, legal: &LegalActions, _: &mut BattleRng) -> Option<Choice> {
        let i = self.indices.lock().ok()?.next()?;
        legal.slot(0).get(i).copied().map(Choice::single)
    }
}

fn indices(text: &str, adjudicate:bool) -> Result<Vec<usize>> {
    text.split(',').map(|s| {
        let fields = s.split(':').collect::<Vec<_>>();
        let [mode,index,iterations,ns] = fields.as_slice() else { return Err("malformed decision".into()); };
        if !matches!(*mode,"Base"|"Forced"|"Unsupported"|"Locked"|"Searched"|"Empty")
            || iterations.parse::<u64>().is_err()
            || !matches!(ns.parse::<u64>(),Ok(t) if adjudicate || t<=250000000) { return Err("bad decision".into()); }
        index.parse().map_err(|_|"bad choice index".into())
    }).collect()
}

fn submissions(teams: &[Team;2], draw: u64, agents: [&dyn Agent;2]) -> Result<Vec<Decision>> {
    let mut battle = prior::opening(&teams[0],&teams[1],SideId::P1,stream_seed(draw,Stream::Battle))?;
    let mut public = PublicTracker::for_format(battle.format());
    let rng = [Stream::AgentP1,Stream::AgentP2].map(|s|rng_for(draw,s));
    let mut mode = play::Mode::Play { first:agents,rest:agents,rng };
    let mut tape = Vec::new();
    let mut decisions = Vec::new();
    for request in 1..=MAX_REQUESTS {
        let before = tape.len();
        play::resolve(&mut battle,&mut public,&mut mode,request,&mut tape)?;
        decisions.extend(tape[before..].iter().filter(|a|a.accepted).map(|a|Decision {
            request,side:a.side,choice:format_choice(&a.choice,1),
        }));
        if battle.is_over() { return Ok(decisions); }
    }
    Err("random match request cap exceeded".into())
}

impl Panel {
    fn game(&self, source: &TeamGenerator, draw: u64, me: SideId, player: usize, row: &str) -> Result<(Game,String)> {
        let cells = row.split('\t').collect::<Vec<_>>();
        let (visits,challenger)=self.registered.unwrap_or((VISITS,FIT));
        let fields=if self.registered.is_some() {
            let [game @ ..,charges,adjusted,checksum]=cells.as_slice() else { return Err("missing deadline columns".into()); };
            let mut hash=porygon::contract::Fnv1a::new();
            hash.write(row.rsplit_once('\t').ok_or("no clock checksum")?.0.as_bytes());
            if !matches!(*adjusted,"0"|"1"|"2") || charges.split(',').any(|ns|ns.parse::<u64>().is_err())
                || hex(&hash.digest())!=*checksum { return Err("invalid clock record".into()); }
            game
        } else { cells.as_slice() };
        let [key,seat,id,score,count,refused,digest,_,choices] = fields else {
            return Err("malformed game".into());
        };
        if *key!=draw.to_string() || *seat!=format!("{me:?}") || *id!=player.to_string() {
            return Err("wrong draw, seat or player".into());
        }
        let keys = [2*draw,2*draw+1].map(splitmix64);
        let generate = |k| source.generate(k).map_err(|e|e.to_string());
        let [a,b] = [generate(keys[0])?,generate(keys[1])?];
        let teams = [a.team,b.team];
        let actions = indices(choices,self.registered.is_some())?;
        let name = [self.base.name(),visits,challenger][player];
        let actor = Recorded { name,indices:Mutex::new(actions.clone().into_iter()) };
        let mut agents = [self.rival.as_ref();2];
        agents[me.index()] = &actor;
        let played = play::verified(&teams,draw,agents)?;
        if actor.indices.lock().map_err(|_|"lost choices")?.len()!=0 ||
            *digest!=hex(&played.digest) || *score!=play::points(&played,me).to_string() ||
            *count!=played.decisions.to_string() || *refused!=played.refused.to_string() {
            return Err("archived game or outcome changed".into());
        }
        *actor.indices.lock().map_err(|_|"lost choices")? = actions.into_iter();
        let decisions = submissions(&teams,draw,agents)?;
        let outcome = match played.result.winner {
            Some(SideId::P1) => Outcome::P1, Some(SideId::P2) => Outcome::P2, None => Outcome::Draw,
        };
        let scenario = Scenario {
            format:Format::gen9_random_battle(),teams,listed:None,seed:[0;4],
            team_seeds:Some(keys.map(|key|seed(SeedKind::Gen5,key).1)),
            choices:decisions.iter().map(|d|(d.side,d.choice.clone())).collect(),
            nicknames:[vec![],vec![]],shiny:[a.shiny,b.shiny],
        };
        let chance = seed(SeedKind::Gen5,stream_seed(draw,Stream::Battle)).0;
        let game = Game::recover(scenario,chance,&decisions,outcome,played.result.turns)?;
        Ok((game,digest.to_string()))
    }
}

pub(super) fn check(oracle: &Path, input: &Path, out: &Path) -> Result<()> {
    let meta = fs::metadata(input).map_err(|e|e.to_string())?;
    if !meta.is_file() || meta.len()>64*1024*1024 { return Err("invalid random match file".into()); }
    let text = fs::read_to_string(input).map_err(|e|e.to_string())?;
    let mut rows = text.lines();
    let panel = Panel::parse(rows.next().ok_or("missing identity")?)?;
    let header=if panel.registered.is_some() { TIMED_HEADER } else { HEADER };
    if rows.next()!=Some(header) || rows.clone().count() as u64!=6*panel.pairs {
        return Err("missing fields or incomplete Random Battle block".into());
    }
    fs::create_dir(out).map_err(|e|e.to_string())?;
    let mut node = Oracle::new(oracle).map_err(|e|e.to_string())?;
    let source = prior::generator()?;
    let mut results = format!("{OUTPUT}\n");
    for draw in panel.start..panel.start+panel.pairs {
        for me in SideId::BOTH {
            let order = if draw.is_multiple_of(2)==(me==SideId::P1) { [0,1,2] } else { [0,2,1] };
            for id in order {
                interrupt::checkpoint();
                let key = format!("{draw}-{me:?}-{id}");
                let (game,digest) = panel.game(&source,draw,me,id,rows.next().ok_or("missing game")?)
                    .map_err(|e|format!("{key}: {e}"))?;
                let row = node.paired(&game,me.foe(),out,&key).map_err(|e|format!("{key}: {e}"))?;
                writeln!(results,"{draw}\t{me:?}\t{id}\t{digest}\t{row}").unwrap();
            }
        }
    }
    node.finish().map_err(|e|e.to_string())?;
    fs::write(out.join("results.tsv"),results).map_err(|e|e.to_string())?;
    eprintln!("{} Random Battle games",panel.pairs*6);
    Ok(())
}

#[test]
fn the_header_binds_both_the_window_and_the_opponent() {
    let line = "gen9randombattle-match-1\t4c081b2837f565cedda0bf6c5fbce1234db76eef7eca338103190d8d0afa9d90\tpikapro-simple-setup-tera\t960102400\t128";
    assert!(Panel::parse(line).is_ok());
    for (from,to) in [("960102400","963379200"),("128","8"),("setup","standard"),("match-1","match-2")] {
        assert!(Panel::parse(&line.replace(from,to)).is_err());
    }
    assert_eq!(indices("Searched:11:6000:10000,Forced:0:0:0",false).unwrap(),[11,0]);
    for bad in ["","Bad:1:0:1","Searched:1:1500:250000001","Empty:0:0:1:1","Forced:-1:0:0"] {
        assert!(indices(bad,false).is_err());
    }
}

#[test]
fn accept_only_scheduled_blocks_of_the_adjudicated_player() {
    assert_eq!(TABLE.lines().count(),29);
    for line in TABLE.lines().skip(1) {
        let cells=line.split('\t').collect::<Vec<_>>();
        let [_,first,n,size,_,id,name,visits,child]=cells.as_slice() else { panic!() };
        let first=first.parse::<u64>().unwrap();
        let end=first+n.parse::<u64>().unwrap();
        let scheduled=|draw| format!("gen9randombattle-match-2\t{id}\t{name}\t{draw}\t{size}\t{visits}\t{child}");
        assert!(Panel::parse(&scheduled(first)).is_ok());
        assert!(Panel::parse(&scheduled(end-size.parse::<u64>().unwrap())).is_ok());
        assert!(Panel::parse(&scheduled(first+1)).is_err());
        assert!(Panel::parse(&scheduled(end)).is_err());
        assert!(Panel::parse(&scheduled(first).replace(*child,FIT)).is_err());
        assert!(Panel::parse(&scheduled(first).replace(*id,"unknown")).is_err());
    }
    assert!(indices("Searched:1:1500:250000001",true).is_ok());
    assert!(indices("Searched:1:1500:-1",true).is_err());
}
