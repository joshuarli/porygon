use super::{Game, Manifest, Outcome, Path, Result, Shard, Teams, archive, fs, hex, interrupt};
use porygon::{Runner, agent::Agent, agents::Heuristic, contract::{DONOR_REV, Fnv1a, ORACLE_REV}};
use std::{io::{self, Read, Write}, process::{Child, Command, Stdio}};

const MAX_TRACE: usize = 16*1024*1024;
const PROGRAM: &str = concat!(env!("CARGO_MANIFEST_DIR"),"/../../tools/oracle_batch.mjs");
const HEADER: &str = "first\tcount\tpassed\tfailed\tp1\tp2\tties\tturns\tdraws\trequests\tchoices\tmoves\ttrapped\tmaybe\tlocked\trecharge\treviving\ttera\treplace\tswitches\trefusals\tmanifest\tdigest";

pub(super) struct Oracle(Child);

enum Capture {
    Trace(String),
    Error(String),
}

fn frame(mut input: impl Read) -> io::Result<Capture> {
    let mut header = [0;5];
    input.read_exact(&mut header)?;
    let size = u32::from_be_bytes(header[1..].try_into().unwrap()) as usize;
    if header[0]>1 || !(1..=MAX_TRACE).contains(&size) {
        return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid Showdown frame"));
    }
    let mut bytes = vec![0;size];
    input.read_exact(&mut bytes)?;
    let text = String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData,e))?;
    Ok(if header[0]==0 { Capture::Trace(text) } else { Capture::Error(text) })
}

impl Oracle {
    pub(super) fn new(oracle: &Path) -> io::Result<Self> {
        Command::new("node").args(["--max-old-space-size=512",PROGRAM]).arg(oracle)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map(Self)
    }

    fn run(&mut self, json: &str) -> io::Result<Capture> {
        if json.contains(['\n','\r']) || json.len()>MAX_TRACE {
            return Err(io::Error::new(io::ErrorKind::InvalidInput,"expected one bounded scenario"));
        }
        let input = self.0.stdin.as_mut().unwrap();
        writeln!(input,"{json}")?;
        input.flush()?;
        frame(self.0.stdout.as_mut().unwrap())
    }

    pub(super) fn paired(&mut self, game: &Game, rival: super::SideId, out: &Path, key: &str) -> Result<String> {
        let json = game.json()?;
        let (trace,result) = match self.run(&json).map_err(|e| format!("{key}: {e}"))? {
            Capture::Trace(text) => {
                let result = game.row(&text,rival);
                (text,result)
            }
            Capture::Error(text) => (text,Err("Showdown rejected the scenario".into())),
        };
        if let Err(error) = &result {
            retain(out,key,&json,&trace,error)?;
        }
        result
    }

    pub(super) fn finish(mut self) -> io::Result<()> {
        drop(self.0.stdin.take());
        if self.0.stdout.as_mut().unwrap().read(&mut [0])? != 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidData,"extra Showdown output"));
        }
        let status = self.0.wait()?;
        if status.success() { Ok(()) } else { Err(io::Error::other(format!("Showdown: {status}"))) }
    }
}

impl Drop for Oracle {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(),Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn retain(out: &Path,key: &str,json: &str,trace: &str,error: &str) -> Result<()> {
    for (extension,text) in [("json",json),("trace",trace),("error",error)] {
        fs::write(out.join(format!("{key}.{extension}")),text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(super) fn counts(game: &Game, tape: &Shard, replaces: usize) -> [usize;17] {
    let t = &game.triggers;
    [usize::from(tape.outcome==Outcome::P1),usize::from(tape.outcome==Outcome::P2),
        usize::from(tape.outcome==Outcome::Draw),usize::from(tape.turns),game.words.len(),
        game.replay.requests.iter().map(Vec::len).sum(),tape.decisions.len(),t.moves,t.trapped,
        t.maybe_trapped,t.locked,t.recharge,t.reviving,t.tera,replaces,t.accepted.iter().sum(),
        t.refused.iter().sum()]
}

pub(super) fn replay(source: &Teams, tape: &Shard, manifest: &Manifest, seed: u64) -> Result<Game> {
    if tape.match_seed != seed || tape.swapped || tape.manifest_hash != manifest.hash() {
        return Err("unexpected seed, side or policy manifest".into());
    }
    let game = Game::replay(source,tape)?;
    let runner = Runner::new([&Heuristic,&Heuristic]);
    let actual = runner.run(game.scenario.teams.clone(),seed,None)?;
    if &Shard::new(manifest,seed,false,actual.outcome,actual.turns,actual.decisions) != tape {
        return Err("decisions or provenance changed under the frozen heuristic".into());
    }
    Ok(game)
}

pub(super) fn compare(oracle: &Path, input: &Path, first: u64, count: u64, out: &Path) -> Result<()> {
    if !(1..=8192).contains(&count) || first.checked_add(count).is_none() {
        return Err("expected 1 to 8192 consecutive seeds".into());
    }
    let source = Teams::gen9ou_sets()?;
    let mut manifest = Manifest::gen9ou("pikapro-teams:sets",Heuristic.name());
    let mut server = Oracle::new(oracle).map_err(|e| e.to_string())?;
    fs::create_dir(out).map_err(|e| format!("{out:?}: {e}"))?;
    let mut next = first;
    let mut failed = 0;
    let mut totals = [0u64;17];
    let mut id = Fnv1a::new();
    for data in [DONOR_REV.as_bytes(),ORACLE_REV.as_bytes(),include_bytes!("../oracle.rs"),
                 include_bytes!("batch.rs"),include_bytes!("../../../../tools/oracle_batch.mjs"),
                 include_bytes!("../../../../tools/oracle_switches.mjs"),include_bytes!("../../Cargo.lock")] {
        id.write(data);
    }
    let n = archive::visit(input, |tape,_| {
        if interrupt::pending() { return Err("interrupted".into()); }
        let seed = next;
        if seed==first { manifest = manifest.clone().for_replay(tape.manifest_hash)?; }
        if seed == first+count { return Err("extra game".into()); }
        let game = replay(&source,tape,&manifest,seed).map_err(|e| format!("seed {seed}: {e}"))?;
        let json = game.json()?;
        let (trace,result) = match server.run(&json).map_err(|e| format!("seed {seed}: {e}"))? {
            Capture::Trace(text) => {
                let result = game.compare_trace(&text);
                (text,result)
            }
            Capture::Error(message) => (message,Err("Showdown rejected the scenario".into())),
        };
        id.write(&tape.encode());
        id.write(json.as_bytes());
        for line in trace.lines().filter(|line| !line.starts_with("|t:|")) {
            id.write(line.as_bytes());
            id.write(b"\n");
        }
        next += 1;
        match result {
            Ok(replaces) => {
                let row = counts(&game,tape,replaces);
                for (sum,value) in totals.iter_mut().zip(row) { *sum += value as u64; }
                id.write(b"pass");
            }
            Err(error) => {
                retain(out,&seed.to_string(),&json,&trace,&error)?;
                id.write(b"failed");
                failed += 1;
            }
        }
        Ok(())
    })?;
    server.finish().map_err(|e| e.to_string())?;
    if n != count || next != first+count || interrupt::pending() { return Err("incomplete comparison".into()); }
    let stats = totals.map(|v| v.to_string()).join("\t");
    let row = format!("{first}\t{count}\t{}\t{failed}\t{stats}\t{}\t{}",n-failed,hex(&manifest.hash()),hex(&id.digest()));
    fs::write(out.join("results.tsv"),format!("{HEADER}\n{row}\n")).map_err(|e| e.to_string())?;
    println!("{row}");
    if failed>0 { return Err(format!("{failed} Showdown divergences in {out:?}")); }
    Ok(())
}

#[test]
fn malformed_and_truncated_frames_are_refused() {
    for header in [[0,0,0,0,0],[1,1,0,0,1],[2,0,0,0,1],[0,0,0,0,4]] {
        assert!(frame(header.as_slice()).is_err());
    }
    assert!(frame(&[0,0,0,0,1,255][..]).is_err());
    assert!(matches!(frame(&[1,0,0,0,1,b'e'][..]).unwrap(),Capture::Error(_)));
}

#[test]
#[ignore = "requires ORACLE pointing at the provisioned Showdown harness"]
fn consecutive_draws_are_independent_and_bad_traces_do_not_pass() {
    let path = std::env::var_os("ORACLE").unwrap();
    let mut oracle = Oracle::new(path.as_ref()).unwrap();
    let mut game = super::scripted(super::ICE_SEED,&super::IceFace).unwrap();
    for n in [0,1,2,0] {
        let original = game.words.clone();
        match n {
            1 => { game.words.pop(); }
            2 => game.words.push(0),
            _ => {}
        }
        let result = oracle.run(&game.json().unwrap()).unwrap();
        game.words = original;
        match result {
            Capture::Error(e) => {
                assert!(n>0,"{e}");
                assert!(e.contains("extra draw") || e.contains("unused random draws"),"{e}");
            }
            Capture::Trace(trace) => {
                assert_eq!(n,0);
                game.compare_trace(&trace).unwrap();
                let edited = trace.replacen("|request|","|removed|",1);
                assert!(game.compare_trace(&edited).is_err());
            }
        }
    }
    oracle.finish().unwrap();
}

#[test]
#[ignore = "requires ORACLE pointing at the provisioned Showdown harness"]
fn generated_teams_cannot_bypass_registered_team_validation() {
    let path = std::env::var_os("ORACLE").unwrap();
    let mut oracle = Oracle::new(path.as_ref()).unwrap();
    let random = r#"{"formatid":"gen9randombattle","seed":"gen5,0000000000000000","teamSeeds":["gen5,0000000000000001","gen5,0000000000000002"],"choices":["p1 move 1"],"draws":[5]}"#;
    let registered = super::scripted(super::ICE_SEED,&super::IceFace).unwrap().json().unwrap();
    for text in [
        random.replace("gen9randombattle","gen9ou"),
        random.replace("gen9randombattle","gen8randombattle"),
        random.replace("0000000000000002","bad"),
        random.replace("\"teamSeeds\":","\"teams\":[\"\",\"\"],\"teamSeeds\":"),
        registered.replace("\"validate\":\"gen9ou\"","\"validate\":null"),
        registered.replace("\"teams\":","\"teamSeeds\":[],\"teams\":"),
    ] {
        let Capture::Error(error) = oracle.run(&text).unwrap() else { panic!("accepted a mixed format") };
        assert!(error.contains("Expected validated OU teams"),"{error}");
    }
    oracle.finish().unwrap();
}
