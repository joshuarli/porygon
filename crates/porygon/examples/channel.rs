//! Replay a teacher's own requests and recorded decisions, offline.
use std::{env, fs, io::{self, Write}, path::Path};
use pikapro::{Battle, BattleOptions, Format, Request, Seed, SideId};
use pikapro_protocol::{Perspective, Renderer, parse_choice_for};
use porygon::{Manifest, Outcome, Shard, Teams, contract::{Stream, match_id, stream_seed},
    engine::MAX_REQUESTS, shard::hex, teams::OPPONENT_MASK};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

use porygon::{contract::Fnv1a, student::{Example, Student}};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};

fn distribution(line: &str, seed: u64, side: SideId, request: u32, actual: &str,
                shown: &pikapro::LegalActions) -> Result<Option<Vec<f64>>> {
    let key = format!("{seed}\t{side:?}\t{request}\t{actual}\t");
    let policy = line.strip_prefix(&key).ok_or_else(|| format!("wrong relabel at {key}"))?;
    let mut options = std::collections::BTreeMap::new();
    let mut total = 0.;
    for entry in policy.split(';') {
        let (name, value) = entry.split_once('=').ok_or("bad policy entry")?;
        let p = value.parse::<f64>()?;
        if !(0.0..=1.0).contains(&p) || options.insert(name, p).is_some() {
            return Err("invalid or repeated probability".into());
        }
        total += p;
    }
    if (total - 1.).abs() > 1e-8 { return Err("unnormalized teacher".into()); }
    if matches!(shown.request(), Request::TeamPreview { .. }) {
        if options.keys().any(|name| !(1..=6).any(|i| {
            let rest: String = (1..=6).filter(|j| *j != i).map(|j| j.to_string()).collect();
            **name == format!("team {i}{rest}")
        })) { return Err("invalid preview target".into()); }
        return Ok(None);
    }
    let values = shown.slot(0).iter().map(|&a| {
        let text = pikapro_protocol::format_choice(&pikapro::Choice::single(a), 1);
        options.remove(text.as_str()).unwrap_or(0.)
    }).collect();
    if !options.is_empty() {
        if options.keys().any(|k| *k != "move 1 terastallize") {
            return Err(format!("unavailable actions at {key} {options:?}").into());
        }
        eprintln!("excluded unoffered tera {key} {options:?}");
        return Ok(None);
    }
    Ok(Some(values))
}

fn channel(source: &Teams, shard: Shard, side: SideId, mut samples: Option<&mut Vec<Example>>,
           mut labels: Option<&mut std::str::Lines<'_>>, visits: bool) -> Result<String> {
    let seed = shard.match_seed;
    let teams = [source.generate(stream_seed(seed, Stream::Teams))?,
        source.generate(stream_seed(seed ^ OPPONENT_MASK, Stream::Teams))?];
    let mut battle = Battle::new(Format::gen9_ou(), teams,
        BattleOptions::new(Seed::fast(stream_seed(seed, Stream::Battle))))?;
    let renderer = Renderer::new(battle.format(), Perspective::Player(side));
    let mut tracker = PublicTracker::for_format(battle.format());
    let mut tape = shard.decisions.iter();
    let mut output = format!("game\t{seed}\t{side:?}\n");
    let mut pending_events = String::new();
    for request in 1..=MAX_REQUESTS {
        if battle.is_over() { break; }
        for line in renderer.log(battle.events()) {
            pending_events.push_str(&line);
            pending_events.push('\n');
        }
        for e in battle.drain_events() { tracker.apply(&e); }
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
            if seat == side && let Some(data) = samples.as_deref_mut() {
                let own = OwnOverlay::from_request(&battle.request_data(side));
                let shown = pikapro::legal::shown_actions(&battle, side, &own.revealed());
                if !shown.is_legal(&choice) { return Err("teacher choice outside visible mask".into()); }
                let target = if let Some(lines) = labels.as_deref_mut() {
                    distribution(lines.next().ok_or("missing search label")?, seed, side,
                        request, &d.choice, &shown)?
                } else { None };
                if (labels.is_none() || target.is_some())
                    && let Some(row) = Example::new(&PlayerView::new(side, &tracker, &own), &shown, choice) {
                    data.push(match target {
                        Some(p) if visits => row.with_distribution(p)?,
                        _ => row,
                    });
                }
            }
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
fn teacher_policy_must_match_request_and_visible_mask() {
    use pikapro::SlotAction;
    let mut slots = std::array::from_fn(|_| pikapro::legal::SlotActions::default());
    slots[0].push(SlotAction::Move { index: 0, target: None, gimmick: None });
    slots[0].push(SlotAction::Switch(4));
    let shown = pikapro::LegalActions::from_slots(Request::Move, slots, 1, 6, 1);
    let read = |text| distribution(text, 68812862, SideId::P2, 4, "switch 5", &shown);
    assert_eq!(read("68812862\tP2\t4\tswitch 5\tswitch 5=0.7;move 1=0.3").unwrap(), Some(vec![0.3, 0.7]));
    assert_eq!(read("68812862\tP2\t4\tswitch 5\tmove 1 terastallize=0.1;move 1=0.9").unwrap(), None);
    for bad in ["68812862\tP1\t4\tswitch 5\tmove 1=1", "68812862\tP2\t4\tswitch 5\tmove 2=1",
                "68812862\tP2\t4\tswitch 5\tmove 1=0.5;move 1=0.5",
                "68812862\tP2\t4\tswitch 5\tmove 1=NaN", "68812862\tP2\t4\tswitch 5\tmove 1=0.5"] {
        assert!(read(bad).is_err());
    }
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
        let mut examples = Vec::new();
        let log = channel(&source, shard.clone(), side, Some(&mut examples), None, false).unwrap();
        assert!(!examples.is_empty());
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
    assert!(channel(&source, shard, SideId::P1, None, None, false).is_err());
}

#[derive(Clone, Copy)]
enum Teacher {
    External,
    Native,
    Winner,
}

impl Teacher {
    fn side(self, native: SideId, result: Outcome) -> Result<Option<SideId>> {
        Ok(match (self, result) {
            (_, Outcome::Aborted) => return Err("aborted training game".into()),
            (Self::External, _) => Some(native.foe()),
            (Self::Native, _) => Some(native),
            (Self::Winner, Outcome::P1) => Some(SideId::P1),
            (Self::Winner, Outcome::P2) => Some(SideId::P2),
            (Self::Winner, Outcome::Draw) => None,
        })
    }
}

#[test]
fn teacher_selection_is_seat_relative_and_draws_have_no_winner() {
    for seat in SideId::BOTH {
        for result in [Outcome::P1, Outcome::P2, Outcome::Draw] {
            assert_eq!(Teacher::External.side(seat, result).unwrap(), Some(seat.foe()));
            assert_eq!(Teacher::Native.side(seat, result).unwrap(), Some(seat));
        }
        assert_eq!(Teacher::Winner.side(seat, Outcome::P1).unwrap(), Some(SideId::P1));
        assert_eq!(Teacher::Winner.side(seat, Outcome::P2).unwrap(), Some(SideId::P2));
        assert_eq!(Teacher::Winner.side(seat, Outcome::Draw).unwrap(), None);
        assert!(Teacher::Winner.side(seat, Outcome::Aborted).is_err());
    }
}

fn main() -> Result<()> {
    let mut dirs: Vec<_> = env::args_os().skip(1).collect();
    if dirs.iter().any(|s| s == "--help" || s == "-h") {
        println!("channel ARENA_DIR...\nEmit verified Foul Play v3 through v10 player logs and choices to stdout.
channel blocks DIR   Read a compact replay archive and its paired receipt (audit only).
channel train linear|mlp ARENA_DIR...   Fit a policy to recorded external actions on stdout.
channel train native|winner ARENA_DIR...   Fit an MLP to the native side or the winner (skip drawn targets).
channel train visits|matched LABELS ARENA_DIR...   Fit to ordered probability rows
or the same eligible recorded choices. Output is a native model on stdout.
Provide one or more arena directories containing pairs.tsv and its shards.
Example: channel external/0-0 >channel.txt");
        return Ok(());
    }
    let blocks = dirs.first().is_some_and(|s| s == "blocks");
    if blocks {
        if dirs.len() != 2 { return Err("expected blocks DIR".into()); }
        dirs.remove(0);
    }
    let mut teacher = Teacher::External;
    let mut soft = None;
    let visits = dirs.get(1).is_some_and(|s| s == "visits");
    let training = if !blocks && dirs.first().is_some_and(|s| s == "train") {
        dirs.remove(0);
        let mlp = match dirs.first().and_then(|s| s.to_str()) {
            Some("mlp") => true, Some("linear") => false,
            Some("native") => { teacher = Teacher::Native; true }
            Some("winner") => { teacher = Teacher::Winner; true }
            Some("visits" | "matched") => {
                soft = Some(fs::read_to_string(dirs.get(1).ok_or("missing labels")?)?);
                dirs.remove(1);
                true
            }
            _ => return Err("expected linear, mlp, native, winner, visits or matched".into()),
        };
        dirs.remove(0);
        Some(mlp)
    } else { None };
    if dirs.is_empty() { return Err("expected at least one arena directory, see channel --help".into()); }
    let mut corpus = Fnv1a::new();
    corpus.write(include_bytes!("channel.rs"));
    corpus.write(match teacher {
        Teacher::Native => b"native",
        Teacher::External => b"external",
        Teacher::Winner => b"winner",
    });
    if let Some(data) = &soft { corpus.write(&[u8::from(visits)]); corpus.write(data.as_bytes()); }
    let mut labels = soft.as_ref().map(|s| s.lines());
    let mut seen = std::collections::HashSet::new();
    let mut examples = Vec::new();
    let source = Teams::gen9ou_sets()?;
    let mut out = io::stdout().lock();
    for dir in dirs {
        let root = Path::new(&dir);
        let receipt = fs::read_to_string(root.join("pairs.tsv"))?;
        let mut lines = receipt.lines();
        let header: Vec<_> = lines.next().ok_or("missing header")?.split('\t').collect();
        let ["experimental-pairs-1", hash, policy, rival] = header.as_slice() else { return Err("bad header".into()); };
        let manifest = |label| Manifest::gen9ou("pikapro-teams:sets", label);
        let supported = ["fp-v3-", "fp-v4-", "fp-v5-", "fp-v6-"].iter().any(|prefix| rival.starts_with(prefix))
            || (training.is_none() && ["fp-v7-", "fp-v8-", "fp-v9-", "fp-v10-"].iter().any(|prefix| rival.starts_with(prefix)));
        if !supported
            || *hash != hex(&manifest(format!("{policy}/{rival}")).hash())
            || lines.next() != Some("seed\tA_as_p1\tA_as_p2") { return Err("expected v3–v6 pairs or v7–v10 audit data".into()); }
        if lines.clone().next().is_none() { return Err("empty receipt".into()); }
        let mut archived = std::collections::HashMap::new();
        if blocks {
            let count = lines.clone().count() * 2;
            porygon::archive::visit(root, |record, _| {
                if archived.len() >= count { return Err("extra archived game".into()); }
                archived.insert(record.match_id, record.clone());
                Ok(())
            })?;
        }
        for line in lines {
            let mut fields = line.split('\t');
            let seed = fields.next().ok_or("missing seed")?.parse()?;
            for seat in SideId::BOTH {
                let id = match_id(&manifest(format!("{policy}/{rival}/{seat:?}")), seed, false);
                let shard = if blocks {
                    archived.remove(&id).ok_or("missing archived game")?
                } else {
                    Shard::read(&root.join(format!("{id}.shard")))?
                };
                if shard.match_id != id || shard.match_seed != seed || shard.swapped
                    || fields.next() != Some(shard.outcome.as_str()) {
                    return Err("mismatched receipt".into());
                }
                if training.is_some() {
                    if !seen.insert(id) { return Err("duplicate match".into()); }
                    corpus.write(&shard.encode());
                    let selected = teacher.side(seat, shard.outcome)?;
                    let rows = selected.map(|_| &mut examples);
                    channel(&source, shard, selected.unwrap_or(seat), rows, labels.as_mut(), visits)?;
                } else {
                    out.write_all(channel(&source, shard, seat.foe(), None, None, false)?.as_bytes())?;
                }
            }
            if fields.next().is_some() { return Err("extra result".into()); }
        }
    }
    if labels.is_some_and(|mut rows| rows.next().is_some()) { return Err("extra labels".into()); }
    if let Some(nonlinear) = training {
        eprintln!("games={} decisions={} corpus={}", seen.len(), examples.len(), hex(&corpus.digest()));
        out.write_all(Student::fit(&mut examples, nonlinear, corpus.digest())?.as_bytes())?;
    }
    out.flush()?;
    Ok(())
}
