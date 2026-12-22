use super::{Agent,BattleRng,Choice,FIT,Fnv1a,LegalActions,Mode,Mutex,Path,Player,PlayerView,Pool,
    Request,Result,Screen,SideId,Stream,Trace,blocks,fs,generate,hex,io,play,points,prior,rng_for};
use crate::distill::replies::pressure::{FIELDS,Label,Menu,label,probe};
use std::{collections::BTreeMap,io::Write};

const PLAYER: &str = "projection-PacedVisits(10)-c772f0bc16c465304336da00c5ad2644cc3f3b6cf9bb2338fee8d626bb32a50a-fitted-replies-6-a3a1f516ee0c15d29bfe4bede84382fb5cf65330445618ca443333bb89eae62a-guarded";
const INPUTS: [&str;3] = [
    "d56c148013dd2024fdb6a30349ca9956ad643f6bb462bd28bd470eecaf024d8c",
    "09df7ee416adb2350acdce87c3b4bc279fc548ba2f6ac64de0e41ddce4ab069b",
    "0be8d6be4c1f810d9dac0820fca4c732fdc8f94c10ef5f40cd26039304523163",
];

fn record<T>(rows: &Mutex<BTreeMap<u16,T>>, turn: u16, retry: bool, value: T) -> Option<()> {
    let mut rows = rows.lock().ok()?;
    if rows.contains_key(&turn)!=retry { return None; }
    rows.insert(turn,value);
    Some(())
}

struct Rival<'a> {
    agent: &'a dyn Agent,
    moves: Mutex<BTreeMap<u16,Label>>,
}

impl Agent for Rival<'_> {
    fn name(&self) -> &str { self.agent.name() }

    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let choice = self.agent.decide(v,legal,rng)?;
        if legal.request()==Request::Move {
            record(&self.moves,v.public.turn,v.own.updated,label(v,choice)?)?;
        }
        Some(choice)
    }
}

#[derive(Clone,Copy)]
pub(super) enum Analysis { Forecast, Bench }

enum Evidence {
    Forecast(Menu),
    Bench(super::bench::Snapshot),
}

struct Reanalysis<'a> {
    actor: Player<'a>,
    analysis: Analysis,
    menus: Mutex<BTreeMap<u16,Option<Evidence>>>,
}

impl Agent for Reanalysis<'_> {
    fn name(&self) -> &str { PLAYER }

    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let mut copy = rng.clone();
        let choice = self.actor.decide(v,legal,rng)?;
        if legal.request()==Request::Move {
            let searched = self.actor.trace.lock().ok()?.played.last()?.mode==Mode::Searched;
            let menu = if searched {
                let seed = (u64::from(copy.next_u32())<<32) | u64::from(copy.next_u32());
                let worlds = self.actor.screen.bank.worlds(v,legal,&mut rng_for(seed,Stream::Teams))?;
                Some(match self.analysis {
                    Analysis::Forecast => Evidence::Forecast(probe(worlds,legal,seed)?),
                    Analysis::Bench => Evidence::Bench(super::bench::snapshot(&self.actor.screen.bank,v,&worlds)?),
                })
            } else { None };
            record(&self.menus,v.public.turn,v.own.updated,menu)?;
        }
        Some(choice)
    }
}

fn game(screen: &Screen<Pool>, opponent: &dyn Agent, draw: u64, me: SideId, line: &str, analysis:Analysis) -> Result<()> {
    let teams = [generate(&screen.source,2*draw)?,generate(&screen.source,2*draw+1)?];
    let actor = Player { rule:super::Rule::Strict,screen,search:Some(&screen.fit),trace:Mutex::new(Trace::new(Some(line))?) };
    let player = Reanalysis { actor,analysis,menus:Mutex::default() };
    let rival = Rival { agent:opponent,moves:Mutex::default() };
    let mut agents = [&rival as &dyn Agent;2];
    agents[me.index()] = &player;
    let battle = play::verified(&teams,draw,agents)?;
    let trace = player.actor.trace.into_inner().map_err(|_|"lost trace")?;
    let score = points(&battle,me);
    let expected = format!("{draw}\t{me:?}\t{FIT}\t{score}\t{}\t{}\t{}\t{}\t{}",battle.decisions,
        battle.refused,hex(&battle.digest),hex(&trace.states.digest()),trace.actions());
    if line!=expected { return Err("forecast replay differs from calibration".into()); }
    let labels = rival.moves.into_inner().map_err(|_|"lost moves")?;
    for (turn,menu) in player.menus.into_inner().map_err(|_|"lost menus")? {
        let Some(menu) = menu else { continue; };
        let played = labels.get(&turn).ok_or("unpaired move")?;
        let row=match menu {
            Evidence::Forecast(menu) => menu.describe(played),
            Evidence::Bench(snapshot) => {
                let Some(target)=played.switch() else { continue; };
                snapshot.describe(&screen.bank,target)?
            }
        };
        println!("{draw}\t{me:?}\t{turn}\t{row}");
    }
    Ok(())
}

fn read(path: &Path, expected: &str) -> Result<String> {
    let source = fs::read_to_string(path).map_err(|e|format!("{}: {e}",path.display()))?;
    let mut id = Fnv1a::new();
    id.write(source.as_bytes());
    if hex(&id.digest())!=expected { return Err(format!("{}: changed calibration",path.display())); }
    Ok(source)
}

pub(super) fn run(dir: &Path, analysis:Analysis) -> Result<()> {
    let screen = Screen::full("6",prior::COUNT)?;
    let fields=match analysis { Analysis::Forecast => FIELDS, Analysis::Bench => super::bench::FIELDS };
    println!("draw\tseat\tturn\t{fields}");
    for (i,b) in blocks("calibration").enumerate() {
        let source = read(&dir.join(format!("{i:03}.tsv")),INPUTS[i])?;
        let mut rows = source.lines().skip(2).filter(|r|r.split('\t').nth(2)==Some("2"));
        for draw in b.start..b.start+b.pairs as u64 {
            for me in SideId::BOTH {
                crate::interrupt::checkpoint();
                game(&screen,screen.opponent(b.window),draw,me,rows.next().ok_or("short calibration")?,analysis)
                    .map_err(|e|format!("draw {draw} {me:?}: {e}"))?;
            }
        }
        if rows.next().is_some() { return Err("trailing fitted game".into()); }
    }
    io::stdout().flush().map_err(|e|e.to_string())
}

#[test]
fn refusals_replace_the_previous_attempt_on_that_turn_only() {
    let log = Mutex::default();
    assert_eq!(record(&log,3,true,1),None);
    record(&log,3,false,2).unwrap();
    assert_eq!(record(&log,3,false,3),None);
    record(&log,3,true,4).unwrap();
    record(&log,4,false,5).unwrap();
    assert_eq!(log.into_inner().unwrap(),BTreeMap::from([(3,4),(4,5)]));
}
