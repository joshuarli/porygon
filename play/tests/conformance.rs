//! The same battles seen three ways: by the engine, by the page's own code and by Showdown.
//!
//! `make play-conformance` runs it. It needs Node and the oracle that
//! `probes/pikapro/scripts/provision-oracle.sh` installs; neither is part of the product.
//! `PLAY_CONFORMANCE_BATTLES` sets the battles per format, and `PLAY_CONFORMANCE_FIRST` skips to a
//! reported battle: 403 for seed 403, 3000403 and so on.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Write;
use std::path::PathBuf;
use std::process::Child;
use std::process::ChildStdin;
use std::process::ChildStdout;
use std::process::Command;
use std::process::Stdio;

use pikapro::BattleRng;
use pikapro::Format;
use pikapro::Seed;
use pikapro::SideId;
use pikapro::state::SideCondition;
use pikapro::state::Terrain;
use pikapro::state::Weather;
use pikapro_protocol::Perspective;
use pikapro_protocol::SetExtras;
use pikapro_protocol::TeamSheet;
use pikapro_rl::session::ChannelSession;
use pikapro_rl::session::SessionOptions;
use pikapro_view::MonFlags;
use pikapro_view::MonView;
use pikapro_view::StatusKind;
use porygon_play::seeds::MatchSeed;
use porygon_play::session::Session;
use porygon_play::session::Setup;
use porygon_play::session::SubmitError;
use porygon_play::session::side_name;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

/// Each format, and whether the page's vendored data covers its Pokémon.
const FORMATS: [(&str, bool); 8] = [
    ("gen9randomdoublesbattle", true),
    ("gen9randombattle", true),
    ("gen9doubles", true),
    ("gen9singles", true),
    ("gen9vgc", true),
    ("gen9ou", true),
    ("championsvgc", true),
    ("championsbss", true),
];
/// The distance between two formats' first seeds.
const FORMAT_SEEDS: u32 = 1_000_000;
/// Seeds of battles in which the page once went wrong: a Revival Blessing with nobody left to send
/// in, stat stages gained behind the owner's Illusion, an added type under a Tera type, and a foe's
/// faint blamed on the Pokémon with Illusion that it was mistaken for.
const PAST_FAULTS: [u32; 5] = [403, 913, 2_000_187, 2_000_251, 3_000_948];
const NAMES: [&str; 2] = ["You", "Porygon"];

#[derive(Deserialize)]
struct PageAnswer {
    view: Value,
    choices: Vec<String>,
    events: Vec<String>,
    unknown: Vec<String>,
    matchups: Vec<String>,
}

/// The page's observer and choice code, run by Node.
struct Page {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Page {
    fn open() -> Self {
        let mut process = Command::new("node")
            .arg("--enable-source-maps")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/target/conformance/client.mjs"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("node");
        let input = process.stdin.take().expect("piped");
        let output = BufReader::new(process.stdout.take().expect("piped"));
        Self { process, input, output }
    }

    fn read(&mut self, battle: u32, side: SideId, lines: &[String]) -> PageAnswer {
        let exchange = json!({"battle": battle, "side": side_name(side), "lines": lines});
        writeln!(self.input, "{exchange}").expect("a running page");
        let mut answer = String::new();
        self.output.read_line(&mut answer).expect("an answer");
        serde_json::from_str(&answer).unwrap_or_else(|error| panic!("{error} in {answer:?} for {exchange}"))
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[derive(Default)]
struct Report {
    requests: BTreeMap<&'static str, u32>,
    choices: u64,
    events: BTreeSet<String>,
    refusals: u32,
    doubled: u32,
    /// By kind: how often, and the first example.
    differences: BTreeMap<String, (u32, String)>,
}

impl Report {
    fn differ(&mut self, kind: String, example: impl FnOnce() -> String) {
        self.differences.entry(kind).or_insert_with(|| (0, example())).0 += 1;
    }
}

struct Played {
    setup: Setup,
    writes: Vec<String>,
    channels: [Vec<String>; 2],
}

#[test]
#[ignore = "needs Node and the pinned Showdown oracle"]
fn the_engine_the_page_and_showdown_agree() {
    let number = |name, default| env::var(name).map_or(default, |value| value.parse().expect("a number"));
    let battles = number("PLAY_CONFORMANCE_BATTLES", 25);
    let skipped = number("PLAY_CONFORMANCE_FIRST", 0) % FORMAT_SEEDS;
    let only = env::var("PLAY_CONFORMANCE_FORMAT").ok();
    let mut failed = false;
    let mut page = Page::open();
    for (row, (id, page_covers_it)) in FORMATS.iter().enumerate() {
        if only.as_deref().is_some_and(|want| want != *id) {
            continue;
        }
        let mut report = Report::default();
        let row = u32::try_from(row).expect("few formats");
        let first = row * FORMAT_SEEDS + skipped;
        let seeds = first..first + battles;
        let past = PAST_FAULTS.into_iter().filter(|seed| seed / FORMAT_SEEDS == row && !seeds.contains(seed));
        let seeds: Vec<u32> = seeds.clone().chain(past).collect();
        let played: Vec<Played> = seeds.iter().map(|&seed| play(id, seed, page_covers_it.then_some(&mut page), &mut report)).collect();
        compare_with_showdown(&played, &mut report);
        println!(
            "{id}: {} battles, page {}, requests {:?}, {} joint choices, {} refusals, {} sides with an Illusion beside its double, events {}",
            seeds.len(),
            if *page_covers_it { "compared" } else { "not covered" },
            report.requests,
            report.choices,
            report.refusals,
            report.doubled,
            report.events.iter().cloned().collect::<Vec<_>>().join(" "),
        );
        for (kind, (count, example)) in &report.differences {
            failed = true;
            println!("  {kind}: {count} times, first {example}");
        }
    }
    assert!(!failed, "the page, the engine and Showdown disagree");
}

fn setup(id: &str, seed: u32) -> Setup {
    let format = Format::by_id(id).expect("a preset");
    let showdown = pikapro_conformance::showdown_format(&format).expect("a Showdown format");
    let mut rng = BattleRng::new(Seed::fast(u64::from(seed)));
    let teams = (!id.contains("random")).then(|| {
        let teams = [(), ()].map(|()| pikapro_conformance::random_team(&format, &mut rng));
        let names = pikapro_conformance::random_nicknames(&teams, u64::from(seed));
        let mut names = names.into_iter();
        teams.map(|team| {
            let extras = names.next().expect("two sides").into_iter();
            let extras = extras.map(|name| SetExtras { name, ..SetExtras::default() }).collect();
            pikapro_protocol::pack_team(&TeamSheet { team, extras }, &format)
        })
    });
    Setup {
        format: showdown.into(),
        names: NAMES.map(str::to_owned),
        seeds: MatchSeed(u64::from(seed)).battle_seeds(),
        teams,
    }
}

fn play(id: &str, seed: u32, mut page: Option<&mut Page>, report: &mut Report) -> Played {
    let setup = setup(id, seed);
    let mut seats = NAMES.map(|name| {
        let options = SessionOptions::default().with_username(Some(name.into()));
        ChannelSession::new(&setup.format, options).expect("a seat")
    });
    let mut rng = BattleRng::new(Seed::fast(u64::from(seed) ^ 0x706c_6179));
    let mut writes = vec![setup.commands()];
    let mut channels = [Vec::new(), Vec::new()];
    let (mut session, mut step) = Session::start(&setup).expect("a battle");
    let mut offers: [Vec<String>; 2] = [Vec::new(), Vec::new()];
    let mut doubled = [[false; 2]; 2];
    loop {
        for side in SideId::BOTH {
            let index = side.index();
            let lines = &step.sides[index].lines;
            if lines.is_empty() {
                continue;
            }
            channels[index].extend(lines.iter().cloned());
            let (requests, mut told): (Vec<String>, Vec<String>) =
                lines.iter().cloned().partition(|line| line.starts_with("|request|"));
            told.extend(requests);
            seats[index].feed_many(&told);
            let seat = &mut seats[index];
            let turn = seat.view().public.turn;
            let place = || format!("seed {seed} turn {turn} {}", side_name(side));
            let asked = seat.needs_action();
            let engine = if asked { joint_choices(seat) } else { BTreeSet::new() };
            if asked {
                *report.requests.entry(request_name(seat)).or_default() += 1;
            }
            let Some(page) = page.as_deref_mut() else {
                offers[index] = engine.into_iter().collect();
                continue;
            };
            let answer = page.read(seed, side, &told);
            report.events.extend(answer.events);
            for line in answer.unknown {
                report.differ(format!("unknown event {}", line.split('|').nth(1).unwrap_or("")), || line);
            }
            let disguised = channels[1 - index].iter().any(|line| line.contains("\"ability\":\"illusion\""));
            if id.contains("random") && !disguised {
                for wrong in answer.matchups {
                    report.differ(format!("matchup {wrong}"), place);
                }
            }
            for (known, public) in doubled[index].iter_mut().zip(&seat.view().public.sides) {
                let first = public.active(0).map(|(row, _)| row);
                if !*known && first.is_some() && first == public.active(1).map(|(row, _)| row) {
                    *known = true;
                    report.doubled += 1;
                }
            }
            let expected = engine_view(seat, asked, doubled[index]);
            for (path, engine, page) in differences(&expected, &answer.view) {
                let kind = path.replacen("/sides/0", "/own", 1).replacen("/sides/1", "/foe", 1);
                let kind = kind.split('/').filter(|part| part.parse::<u8>().is_err()).collect::<Vec<_>>().join("/");
                report.differ(format!("view {kind}"), || format!("{} {path}: engine {engine}, page {page}", place()));
            }
            if asked {
                let offered: BTreeSet<String> = answer.choices.iter().map(|choice| spelling(choice)).collect();
                report.choices += offered.len() as u64;
                if engine != offered && !names_every_lead(&engine, &offered) {
                    let missing: Vec<_> = engine.difference(&offered).take(3).collect();
                    let extra: Vec<_> = offered.difference(&engine).take(3).collect();
                    report.differ("joint choices".into(), || format!("{}: missing {missing:?}, extra {extra:?}", place()));
                }
            }
            offers[index] = answer.choices;
        }
        if session.finished().is_some() {
            return Played { setup, writes, channels };
        }
        let side = if session.waiting_for(SideId::P1) { SideId::P1 } else { SideId::P2 };
        let choice = pick(&offers[side.index()], &mut rng);
        writes.push(format!(">{} {choice}", side_name(side)));
        step = match session.submit(side, &choice) {
            Ok(step) => step,
            Err(SubmitError::Refused { message, step }) => {
                report.refusals += 1;
                if !message.starts_with("[Unavailable choice]") {
                    report.differ("refused choice".into(), || format!("seed {seed}: {choice}: {message}"));
                }
                offers[side.index()].retain(|offer| *offer != choice);
                step
            }
            Err(error) => panic!("seed {seed}: {choice}: {error}"),
        };
    }
}

/// Mostly attacks, so that battles end.
fn pick(offers: &[String], rng: &mut BattleRng) -> String {
    let staying: Vec<&String> = offers.iter().filter(|offer| !offer.contains("switch")).collect();
    if !staying.is_empty() && rng.random(5) != 0 {
        return staying[rng.random(staying.len() as u32) as usize].clone();
    }
    offers[rng.random(offers.len() as u32) as usize].clone()
}

/// Singles names only its lead, and Showdown keeps the others in order behind it.
fn names_every_lead(engine: &BTreeSet<String>, offered: &BTreeSet<String>) -> bool {
    let lead = |choice: &String| choice.strip_prefix("team ").map(|order| order[..1].to_owned());
    let leads: BTreeSet<_> = engine.iter().map(lead).collect();
    let single = offered.iter().all(|choice| choice.len() == "team 1".len());
    single && !leads.contains(&None) && leads == offered.iter().map(lead).collect()
}

fn request_name(seat: &ChannelSession) -> &'static str {
    match seat.view().own.request {
        pikapro_view::OwnRequest::Wait => "wait",
        pikapro_view::OwnRequest::TeamPreview { .. } => "team",
        pikapro_view::OwnRequest::Move => "move",
        pikapro_view::OwnRequest::ForceSwitch { .. } => "switch",
    }
}

/// One spelling for the several Showdown reads alike.
fn spelling(choice: &str) -> String {
    if let Some(order) = choice.strip_prefix("team ") {
        return format!("team {}", order.replace([',', ' '], "").replace("team", ""));
    }
    let slots = choice.split(',').map(|slot| {
        let mut words: Vec<&str> = slot.split_whitespace().map(|word| word.trim_start_matches('+')).collect();
        if words.len() > 2 {
            words[2..].sort_unstable();
        }
        words.join(" ")
    });
    slots.collect::<Vec<_>>().join(", ")
}

fn joint_choices(seat: &mut ChannelSession) -> BTreeSet<String> {
    let slots = seat.format().active_per_side();
    let legal = seat.legal();
    legal.joint().iter().map(|choice| spelling(&pikapro_protocol::format_choice(choice, slots))).collect()
}

/// `doubled` marks the sides that showed an Illusion beside the Pokémon it copies. The engine keeps one
/// public record for both, so it cannot tell them apart for the rest of the battle; the page can.
fn engine_view(seat: &ChannelSession, asked: bool, doubled: [bool; 2]) -> Value {
    let view = seat.view();
    let dex = seat.format().dex;
    let slots = seat.format().active_per_side();
    let field = &view.public.field;
    let status = |status: StatusKind| match status {
        StatusKind::None => Value::Null,
        StatusKind::Burn => json!("brn"),
        StatusKind::Freeze => json!("frz"),
        StatusKind::Paralysis => json!("par"),
        StatusKind::Poison => json!("psn"),
        StatusKind::Toxic => json!("tox"),
        StatusKind::Sleep => json!("slp"),
    };
    let body = |mon: &MonView| {
        let tera = mon.tera_type.filter(|_| mon.flags.has(MonFlags::TERASTALLIZED));
        json!({
            "species": dex.species(mon.species).name,
            "level": mon.level,
            "hp": [mon.hp.hp, mon.hp.max],
            "status": status(mon.status),
            "fainted": mon.is_fainted(),
            "tera": tera.map(|tera| tera.name()),
        })
    };
    let rooms = [
        ("gravity", field.gravity),
        ("magicroom", field.magic_room),
        ("trickroom", field.trick_room),
        ("wonderroom", field.wonder_room),
    ];
    let sides: Vec<Value> = [view.me, view.me.foe()]
        .into_iter()
        .map(|side| {
            let public = &view.public.sides[side.index()];
            let conditions: BTreeMap<String, u8> = SideCondition::ALL
                .into_iter()
                .filter(|condition| !matches!(condition, SideCondition::WideGuard | SideCondition::QuickGuard))
                .filter(|&condition| public.condition(condition).layers > 0)
                .map(|condition| (format!("{condition:?}").to_lowercase(), public.condition(condition).layers))
                .collect();
            let active: Vec<Value> = (0..slots)
                .map(|slot| {
                    let Some((row, mon)) = public.active(slot) else { return Value::Null };
                    if mon.is_fainted() {
                        return Value::Null;
                    }
                    let mut shown = body(mon);
                    if side == view.me {
                        // The engine learns of its own disguises from the next request that asks for a choice.
                        let own = view.own.mons.get(slot).filter(|_| asked);
                        let Some(own) = own else { return json!({}) };
                        if view.own_row(own.id) != Some(row) {
                            return json!({"species": dex.species(own.species).name, "level": own.level});
                        }
                        shown["hp"] = json!([own.hp, own.max_hp]);
                    }
                    let types = view.public.types(side, slot).expect("a Pokémon with types");
                    let added = public.slots[slot].added_type;
                    let types: Vec<&str> =
                        [Some(types.primary), types.secondary, added].into_iter().flatten().map(|kind| kind.name()).collect();
                    shown["types"] = json!(types);
                    shown["boosts"] = json!(public.slots[slot].boosts);
                    shown
                })
                .collect();
            if doubled[side.index()] {
                return json!({"conditions": conditions});
            }
            json!({"conditions": conditions, "active": active})
        })
        .collect();
    json!({
        "turn": view.public.turn,
        "weather": field.weather.map(|weather| match weather {
            Weather::Sun => "Sun",
            Weather::Rain => "Rain",
            Weather::Sand => "Sand",
            Weather::Snow => "Snow",
            Weather::HarshSun => "Harsh Sunshine",
            Weather::HeavyRain => "Heavy Rain",
            Weather::StrongWinds => "Strong Winds",
        }),
        "terrain": field.terrain.map(|terrain| match terrain {
            Terrain::Electric => "Electric",
            Terrain::Grassy => "Grassy",
            Terrain::Misty => "Misty",
            Terrain::Psychic => "Psychic",
        }),
        "rooms": rooms.iter().filter(|(_, turns)| turns.is_some()).map(|(name, _)| *name).collect::<Vec<_>>(),
        "sides": sides,
    })
}

/// Every place where the page lacks something the engine has, or has it differently.
fn differences(engine: &Value, page: &Value) -> Vec<(String, Value, Value)> {
    let names: Vec<String> = match (engine, page) {
        (Value::Object(fields), Value::Object(_)) => fields.keys().cloned().collect(),
        (Value::Array(left), Value::Array(right)) => (0..left.len().max(right.len())).map(|at| at.to_string()).collect(),
        _ if engine == page => return Vec::new(),
        _ => return vec![(String::new(), engine.clone(), page.clone())],
    };
    let at = |value: &Value, name: &str| value.pointer(&format!("/{name}")).cloned().unwrap_or(Value::Null);
    let mut found = Vec::new();
    for name in names {
        let (left, right) = (at(engine, &name), at(page, &name));
        if name == "hp" && same_hp(&left, &right) {
            continue;
        }
        for (path, left, right) in differences(&left, &right) {
            found.push((format!("/{name}{path}"), left, right));
        }
    }
    found
}

/// Custom games tell the page a foe's exact HP, of which the engine keeps the percentage.
fn same_hp(engine: &Value, page: &Value) -> bool {
    let part = |value: &Value, at: usize| value[at].as_f64().expect("HP");
    let (hp, max) = (part(engine, 0), part(engine, 1));
    if max != 100.0 {
        return engine == page;
    }
    (hp / max - part(page, 0) / part(page, 1)).abs() < 0.011
}

fn compare_with_showdown(played: &[Played], report: &mut Report) {
    let cases: Vec<Value> = played.iter().map(|battle| json!({"writes": battle.writes})).collect();
    let script = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("conformance-{}.json", std::process::id()));
    fs::write(&script, serde_json::to_vec(&cases).expect("JSON")).expect("a script");
    let oracle = concat!(env!("CARGO_MANIFEST_DIR"), "/../.probe-cache/showdown-oracle/stream.mjs");
    let output = Command::new("node").arg(oracle).arg(&script).stderr(Stdio::inherit()).output().expect("node");
    let _ = fs::remove_file(&script);
    assert!(output.status.success(), "the oracle failed");
    let results: Vec<Value> = serde_json::from_slice(&output.stdout).expect("oracle results");
    assert_eq!(results.len(), played.len());
    for (battle, result) in played.iter().zip(&results) {
        assert_eq!(result["error"], Value::Null, "{:?}", battle.setup);
        for side in SideId::BOTH {
            let showdown = showdown_channel(result, side);
            let ours: Vec<&str> = battle.channels[side.index()].iter().map(String::as_str).filter(|line| kept(line)).collect();
            let first = (0..ours.len().max(showdown.len())).find(|&at| ours.get(at).copied() != showdown.get(at).map(String::as_str));
            if let Some(at) = first {
                report.differ("Showdown channel".into(), || {
                    format!("{} line {at}: ours {:?}, Showdown {:?}", side_name(side), ours.get(at), showdown.get(at))
                });
            }
        }
    }
}

fn showdown_channel(result: &Value, side: SideId) -> Vec<String> {
    let mut lines = Vec::new();
    for message in result["messages"].as_array().expect("messages") {
        let message = message.as_str().expect("text");
        if let Some(update) = message.strip_prefix("update\n") {
            lines.extend(pikapro_server::stream::extract(update, Perspective::Player(side)));
        } else if let Some(update) = message.strip_prefix(&format!("sideupdate\n{}\n", side_name(side))) {
            lines.extend(update.split('\n').map(str::to_owned));
        }
    }
    lines.retain(|line| kept(line));
    lines
}

/// Showdown's clock and its custom-game debug output have no counterpart.
fn kept(line: &str) -> bool {
    !line.starts_with("|t:|") && !line.starts_with("|debug|")
}
