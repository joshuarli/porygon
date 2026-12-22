use super::{Agent,BattleRng,Choice,Fnv1a,Heuristic,LegalActions,Manifest,Observer,OnceLock,
    OPPONENT_MASK,PlayerView,Request,Result,Runner,SOURCE,Shard,Stream,Teams,description,
    format_choice,hex,selection,stream_seed};
use pikapro::SideId;
use porygon::{play_verified,shard::parse_hex32};
use std::{io::{BufRead,Read,Write},sync::atomic::{AtomicBool,Ordering}};

struct Opening {
    initial: Choice,
    options: Vec<(Choice,String)>,
}

struct Trial<'a> {
    actor: &'a dyn Agent,
    proposal: Option<Choice>,
    opening: OnceLock<Opening>,
    refused: AtomicBool,
}

impl<'a> Trial<'a> {
    fn new(actor: &'a dyn Agent, proposal: Option<Choice>) -> Self {
        Self { actor,proposal,opening:OnceLock::new(),refused:AtomicBool::new(false) }
    }
}

impl Agent for Trial<'_> {
    fn name(&self) -> &str { self.actor.name() }

    fn decide(&self,view: &PlayerView<'_>,legal: &LegalActions,rng: &mut BattleRng) -> Option<Choice> {
        let original = self.actor.decide(view,legal,rng)?;
        if view.turn()!=1 || legal.request()!=Request::Move { return Some(original); }
        if view.own.updated {
            self.refused.store(true,Ordering::Relaxed);
            return Some(original);
        }
        let options = legal.slot(0).iter().map(|&a| Some((Choice::single(a),selection(view,a)?)))
            .collect::<Option<Vec<_>>>()?;
        self.opening.set(Opening { initial:original,options }).ok()?;
        Some(self.proposal.unwrap_or(original))
    }
}

fn respond(source: &Teams,manifest: &Manifest,line: &str,hash: &mut Fnv1a) -> Result<(String,usize)> {
    let (side,expected) = line.split_once('\t').ok_or("missing seat")?;
    let me = match side { "1"=>SideId::P1,"2"=>SideId::P2,_=>return Err("invalid seat".into()) };
    let seed = expected.split_once('\t').and_then(|(s,_)| s.parse::<u64>().ok()).ok_or("missing seed")?;
    let teams = [source.generate(stream_seed(seed,Stream::Teams))?,
                 source.generate(stream_seed(seed^OPPONENT_MASK,Stream::Teams))?];
    let seats = [Observer::default(),Observer::default()];
    let baseline = Trial::new(&seats[me.index()],None);
    let agents = SideId::BOTH.map(|s| if s==me { &baseline as &dyn Agent } else { &seats[s.index()] });
    let original = play_verified(&Runner::new(agents),teams.clone(),seed)?;
    let opening = baseline.opening.into_inner().ok_or("no opening menu")?;
    let tape = Shard::new(manifest,seed,false,original.outcome,original.turns,original.decisions.clone());
    let [p1,p2] = seats;
    if description(&tape,p1,p2)?!=expected { return Err(format!("catalog mismatch at {seed}")); }
    hash.write(line.as_bytes());
    hash.write(&tape.encode());
    let mut trials = Vec::new();
    let mut initial = None;
    for (action,label) in &opening.options {
        let trial = Trial::new(&Heuristic,Some(*action));
        let actors = SideId::BOTH.map(|s| if s==me { &trial as &dyn Agent } else { &Heuristic });
        let game = play_verified(&Runner::new(actors),teams.clone(),seed)?;
        let view = trial.opening.into_inner().ok_or("missing intervention")?;
        if view.initial!=opening.initial || view.options!=opening.options ||
           game.decisions.get(..2)!=original.decisions.get(..2) ||
           game.decisions.get(2+me.foe().index())!=original.decisions.get(2+me.foe().index()) {
            return Err("preview, opening menu or simultaneous reply changed".into());
        }
        if *action==opening.initial {
            if game!=original { return Err("incumbent replay changed".into()); }
            initial = Some(label.as_str());
        }
        let accepted = game.decisions.get(2+me.index()).filter(|a| a.request==2 && a.side==me)
            .ok_or("missing accepted action")?;
        let (submitted,actual) = opening.options.iter().find(|(a,_)| format_choice(a,1)==accepted.choice)
            .ok_or("retry outside the original menu")?;
        if (*submitted!=*action)!=trial.refused.into_inner() { return Err("unexplained substitution".into()); }
        let points = game.winner.map_or(1,|winner| u8::from(winner==me)*2);
        trials.push(format!("{label}/{actual}/{points}"));
        let forced = Manifest::gen9ou(SOURCE,format!("attempt-{}-{side}-{label}",Heuristic.name()));
        hash.write(&Shard::new(&forced,seed,false,game.outcome,game.turns,game.decisions).encode());
    }
    let first = initial.ok_or("incumbent missing from shown menu")?;
    let reply = format!("{seed}\t{side}\t{first}\t{}\t{}\n",trials.len(),trials.join(","));
    hash.write(reply.as_bytes());
    Ok((reply,trials.len()))
}

pub(super) fn compare(id: &str,mut input: impl BufRead,mut output: impl Write) -> Result<()> {
    let manifest = Manifest::gen9ou(SOURCE,Heuristic.name()).for_replay(parse_hex32(id)?)?;
    let source = Teams::gen9ou_sets()?;
    let mut hash = Fnv1a::new();
    hash.write(include_bytes!("../experience.rs"));
    hash.write(include_bytes!("actions.rs"));
    hash.write(include_bytes!("../../../../Cargo.lock"));
    hash.write(&manifest.hash());
    let (mut n,mut games) = (0,0);
    let mut line = String::new();
    loop {
        line.clear();
        let len = (&mut input).take(2049).read_line(&mut line).map_err(|e| e.to_string())?;
        if len==0 { break; }
        if len>2048 || !line.ends_with('\n') { return Err("invalid comparison row".into()); }
        let (reply,count) = respond(&source,&manifest,&line,&mut hash)?;
        output.write_all(reply.as_bytes()).and_then(|()| output.flush()).map_err(|e| e.to_string())?;
        games += count;
        n += 1;
    }
    if n==0 { return Err("no opening queries".into()); }
    writeln!(output,"end\t{n}\t{games}\t{}",hex(&hash.digest()))
        .and_then(|()| output.flush()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row;

    fn fixture(seed: u64) -> (String,String) {
        let source = Teams::gen9ou_sets().unwrap();
        let manifest = Manifest::gen9ou(SOURCE,Heuristic.name());
        let teams = [seed,seed^OPPONENT_MASK].map(|key| source.generate(stream_seed(key,Stream::Teams)).unwrap());
        let game = play_verified(&Runner::new([&Heuristic;2]),teams,seed).unwrap();
        let tape = Shard::new(&manifest,seed,false,game.outcome,game.turns,game.decisions);
        (hex(&manifest.hash()),row(&source,&manifest,&tape,seed).unwrap())
    }

    #[test]
    fn replay_incumbents_and_both_orders_before_forcing_moves() {
        let (id,row) = fixture(589824059);
        let text = format!("1\t{row}2\t{row}");
        let run = || {
            let mut output = Vec::new();
            compare(&id,text.as_bytes(),&mut output).unwrap();
            String::from_utf8(output).unwrap()
        };
        let report = run();
        assert_eq!(report,run());
        let mut lines = report.lines();
        let first = lines.next().unwrap();
        let second = lines.next().unwrap();
        assert!(first.starts_with("589824059\t1\tswitch:golem\t"));
        assert!(first.contains("switch:golem/switch:golem/2"));
        assert!(second.contains("move:powergem/move:powergem/0"));
        assert!(second.contains("tera:powergem/tera:powergem/"));
        assert!(lines.next().unwrap().starts_with("end\t2\t"));
        assert!(lines.next().is_none());
    }

    #[test]
    fn hidden_trapping_is_counted_as_a_retry_of_the_proposed_switch() {
        let (id,row) = fixture(590719346);
        let mut output = Vec::new();
        compare(&id,format!("1\t{row}").as_bytes(),&mut output).unwrap();
        let report = String::from_utf8(output).unwrap();
        assert_eq!(report.matches("switch:").count(),5);
        assert!(report.contains("switch:appletun/move:closecombat/2"));
        assert_eq!(report.matches("/move:closecombat/2").count(),6);
    }

    #[test]
    fn reject_modified_seats_orders_actions_and_manifest() {
        let (id,row) = fixture(589824059);
        for input in [String::new(),format!("3\t{row}"),format!("1\t{}",row.trim_end()),
            format!("2\t{}",row.replace("switch:golem","switch:blaziken")),
            format!("1\t{}",row.replace("oricorio,blaziken","blaziken,oricorio"))] {
            let mut output = Vec::new();
            assert!(compare(&id,input.as_bytes(),&mut output).is_err());
            assert!(output.is_empty());
        }
        assert!(compare(&"0".repeat(64),row.as_bytes(),Vec::new()).is_err());
    }
}
