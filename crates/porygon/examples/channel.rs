//! Replay only the external seat's requests and recorded decisions, offline.
use std::{env, fs, io::{self, Write}, path::Path};
use pikapro::{Battle, BattleOptions, Format, Request, Seed, SideId};
use pikapro_protocol::{Perspective, Renderer, parse_choice_for};
use porygon::{Manifest, Outcome, Shard, Teams, contract::{Stream, match_id, stream_seed},
    engine::MAX_REQUESTS, shard::hex, teams::OPPONENT_MASK};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn channel(source: &Teams, shard: Shard, side: SideId) -> Result<String> {
    let seed = shard.match_seed;
    let teams = [source.generate(stream_seed(seed, Stream::Teams))?,
        source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?];
    let mut battle = Battle::new(Format::gen9_ou(), teams,
        BattleOptions::new(Seed::fast(stream_seed(seed, Stream::Battle))))?;
    let renderer = Renderer::new(battle.format(), Perspective::Player(side));
    let mut tape = shard.decisions.iter();
    let mut output = format!("game\t{seed}\t{side:?}\n");
    let mut pending_events = String::new();
    for request in 1..=MAX_REQUESTS {
        if battle.is_over() { break; }
        for line in renderer.log(battle.events()) {
            pending_events.push_str(&line);
            pending_events.push('\n');
        }
        battle.drain_events().for_each(drop);
        let pending = SideId::BOTH.map(|s| battle.request(s) != Request::Wait);
        for seat in SideId::BOTH.into_iter().filter(|s| pending[s.index()]) {
            let d = tape.next().ok_or("short tape")?;
            if (request, seat) != (d.request, d.side) { return Err("request drift".into()); }
            if seat == side {
                output.push_str(&pending_events);
                pending_events.clear();
                let json = renderer.request_json(&battle.request_data(side));
                output.push_str(&format!("|request|{},\"rqid\":{request}}}\nchoice\t{}\n",
                    json.strip_suffix('}').ok_or("bad request")?, d.choice));
            }
            let choice = parse_choice_for(&battle, seat, &d.choice, &[]).map_err(|e| format!("{e:?}"))?;
            battle.submit(seat, choice).map_err(|e| format!("{e:?}"))?;
        }
    }
    let result = battle.result().ok_or("missing result")?;
    let outcome = match result.winner {
        Some(SideId::P1) => Outcome::P1, Some(SideId::P2) => Outcome::P2, None => Outcome::Draw,
    };
    if outcome != shard.outcome || result.turns != shard.turns || tape.next().is_some() {
        return Err("replay drift".into());
    }
    Ok(output)
}

#[test]
fn replay_emits_only_requested_side_and_rejects_drift() {
    use porygon::{Runner, agents::Random};
    let source = Teams::gen9ou_sets().unwrap();
    let seed = 68812810;
    let teams = [seed, seed ^ OPPONENT_MASK].map(|s| source.generate(stream_seed(s, Stream::Teams)).unwrap());
    let game = Runner::new([&Random, &Random]).run(teams, seed, None).unwrap();
    let mut shard = Shard::new(&Manifest::gen9ou("pikapro-teams:sets", "test"),
        seed, false, game.outcome, game.turns, game.decisions);
    for side in SideId::BOTH {
        let log = channel(&source, shard.clone(), side).unwrap();
        let own = shard.decisions.iter().filter(|d| d.side == side).map(|d| d.choice.as_str()).collect::<Vec<_>>();
        let choices = log.lines().filter_map(|s| s.strip_prefix("choice\t")).collect::<Vec<_>>();
        assert_eq!(choices, own);
        assert!(log.lines().last().unwrap().starts_with("choice\t"));
        let requests = log.lines().filter(|s| s.starts_with("|request|")).collect::<Vec<_>>();
        assert_eq!(requests.len(), own.len());
        let marker = format!("\"id\":\"{}\"", pikapro_protocol::side_id(side));
        assert!(requests.iter().all(|s| s.contains(&marker)));
    }
    shard.decisions[0].request += 1;
    assert!(channel(&source, shard, SideId::P1).is_err());
}

fn main() -> Result<()> {
    let dirs: Vec<_> = env::args_os().skip(1).collect();
    if dirs.iter().any(|s| s == "--help" || s == "-h") {
        println!("channel ARENA_DIR...\nEmit verified Foul Play v3 player logs and choices to stdout.
Provide one or more arena directories containing pairs.tsv and its shards.
Example: channel external/0-0 >channel.txt");
        return Ok(());
    }
    if dirs.is_empty() { return Err("expected at least one arena directory, see channel --help".into()); }
    let source = Teams::gen9ou_sets()?;
    let mut out = io::stdout().lock();
    for dir in dirs {
        let root = Path::new(&dir);
        let receipt = fs::read_to_string(root.join("pairs.tsv"))?;
        let mut lines = receipt.lines();
        let header: Vec<_> = lines.next().ok_or("missing header")?.split('\t').collect();
        let ["experimental-pairs-1", hash, policy, rival] = header.as_slice() else { return Err("bad header".into()); };
        let manifest = |label| Manifest::gen9ou("pikapro-teams:sets", label);
        if !rival.starts_with("fp-v3-") || *hash != hex(&manifest(format!("{policy}/{rival}")).hash())
            || lines.next() != Some("seed\tA_as_p1\tA_as_p2") { return Err("expected v3 pairs".into()); }
        if lines.clone().next().is_none() { return Err("empty receipt".into()); }
        for line in lines {
            let mut fields = line.split('\t');
            let seed = fields.next().ok_or("missing seed")?.parse()?;
            for seat in SideId::BOTH {
                let id = match_id(&manifest(format!("{policy}/{rival}/{seat:?}")), seed, false);
                let shard = Shard::read(&root.join(format!("{id}.shard")))?;
                if shard.match_id != id || fields.next() != Some(shard.outcome.as_str()) {
                    return Err("mismatched receipt".into());
                }
                out.write_all(channel(&source, shard, seat.foe())?.as_bytes())?;
            }
            if fields.next().is_some() { return Err("extra result".into()); }
        }
    }
    out.flush()?;
    Ok(())
}
