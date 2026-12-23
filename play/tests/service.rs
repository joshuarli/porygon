mod support;

use std::collections::HashSet;
use std::fs;
use std::time::Duration;
use std::time::Instant;

use porygon_play::agents::AgentKind;
use porygon_play::contract::ApiErrorCode;
use porygon_play::contract::Envelope;
use porygon_play::contract::RecordStatus;
use porygon_play::contract::ServerEvent;
use porygon_play::record::BattleRecord;
use support::Service;
use support::play_to_the_end;

#[test]
fn battles_play_to_a_verified_record_and_rematch_without_a_restart() {
    let service = Service::start("battles", AgentKind::default(), 11);
    let mut battles = HashSet::new();
    let mut teams = HashSet::new();
    for round in 0..4 {
        let events = play_to_the_end(&service, round);
        let sequences: Vec<u32> = events.iter().map(|envelope| envelope.sequence).collect();
        assert_eq!(sequences, (0..).take(events.len()).collect::<Vec<u32>>());
        let last = events.last().expect("events");
        let ServerEvent::BattleEnded { seed, record: RecordStatus::Verified { file }, .. } = &last.event else {
            panic!("a verified battle, not {:?}", last.event);
        };
        let record = BattleRecord::read(file.as_ref()).expect("a readable record");
        assert_eq!(record.verify(), Ok(()));
        assert_eq!((&record.battle, &record.seeds.match_seed), (&last.battle, seed));
        assert_eq!(seed == "11", round == 0, "only the first battle uses the given seed");
        assert!(battles.insert(last.battle.clone()));
        assert!(teams.insert(first_team(&events)));
        let refused = service.choose(&last.battle, 1, "default").expect_err("the battle is over");
        assert_eq!(refused.code, ApiErrorCode::BattleOver);
        service.new_battle(&last.battle).expect("a rematch");
        let again = service.new_battle(&last.battle).expect_err("a repeated click");
        assert_eq!(again.code, ApiErrorCode::StaleBattle);
    }
    assert_eq!(fs::read_dir(&service.records).expect("records").count(), 4);
}

#[test]
fn an_edited_record_no_longer_verifies() {
    let service = Service::start("edited", AgentKind::Random, 5);
    let events = play_to_the_end(&service, 9);
    let ServerEvent::BattleEnded { record: RecordStatus::Verified { file }, .. } = &events.last().unwrap().event
    else {
        panic!("a verified battle");
    };
    let record = BattleRecord::read(file.as_ref()).expect("a record");
    let mut other_seed = record.clone();
    other_seed.seeds.battle = record.seeds.teams[0].clone();
    let mut shorter = record.clone();
    shorter.decisions.pop();
    let mut other_log = record.clone();
    other_log.log_digest = "00".repeat(32);
    for edited in [other_seed, shorter, other_log] {
        assert!(edited.verify().is_err());
    }
}

#[test]
fn choices_are_checked_before_they_reach_the_battle() {
    let service = Service::start("choices", AgentKind::Heuristic, 3);
    let (battle, request) = first_request(&service);
    let refusal = |battle: &str, request, choice: &str| {
        service.choose(battle, request, choice).expect_err("a refusal").code
    };
    assert_eq!(refusal("another", request, "default"), ApiErrorCode::StaleBattle);
    assert_eq!(refusal(&battle, request + 1, "default"), ApiErrorCode::StaleRequest);
    assert_eq!(refusal(&battle, 0, "default"), ApiErrorCode::StaleRequest);
    for text in ["", "undo", "default\n>p2 default", "default\n>forcewin p1", "forfeit", &"move 1 ".repeat(99)] {
        assert_eq!(refusal(&battle, request, text), ApiErrorCode::BadRequest, "{text:?}");
    }
    for text in ["move 9, move 1", "move 1", "switch 1, switch 2", "switch 3, switch 3", "move 1 +9, move 1 +9"] {
        assert_eq!(refusal(&battle, request, text), ApiErrorCode::IllegalChoice, "{text:?}");
    }
    service.choose(&battle, request, "default").expect("a legal choice");
    let repeated = refusal(&battle, request, "default");
    assert!(matches!(repeated, ApiErrorCode::AlreadyAnswered | ApiErrorCode::StaleRequest), "{repeated:?}");
}

#[test]
fn only_this_page_can_use_the_service() {
    let service = Service::start("origins", AgentKind::Random, 1);
    let host = service.host();
    let port = service.address.port();
    let get = |path: &str, headers: &str| service.send(&format!("GET {path} HTTP/1.1\r\n{headers}\r\n")).0;
    assert_eq!(get("/", &format!("Host: {host}\r\n")), 200);
    assert_eq!(get("/", &format!("Host: localhost:{port}\r\nOrigin: http://localhost:{port}\r\n")), 200);
    assert_eq!(get("/missing", &format!("Host: {host}\r\n")), 404);
    assert_eq!(get("/../Cargo.toml", &format!("Host: {host}\r\n")), 404);
    for headers in [
        String::new(),
        format!("Host: attacker.example:{port}\r\n"),
        format!("Host: {host}\r\nOrigin: https://attacker.example\r\n"),
        format!("Host: {host}\r\nOrigin: null\r\n"),
        format!("Host: {host}\r\nOrigin: http://127.0.0.1:1\r\n"),
        format!("Host: {host}\r\nSec-Fetch-Site: cross-site\r\n"),
        format!("Host: {host}\r\nSec-Fetch-Site: same-site\r\n"),
    ] {
        assert_eq!(get("/api/events", &headers), 403, "{headers}");
    }
    let battle = first_request(&service).0;
    let body = format!("{{\"battle\":\"{battle}\"}}");
    let post = |headers: &str, body: &str| {
        service.send(&format!("POST /api/new HTTP/1.1\r\nHost: {host}\r\n{headers}\r\n{body}")).0
    };
    let length = body.len();
    assert_eq!(post(&format!("Content-Type: text/plain\r\nContent-Length: {length}\r\n"), &body), 400);
    assert_eq!(post("Content-Type: application/json\r\nContent-Length: 9999999\r\n", ""), 400);
    assert_eq!(post("Content-Type: application/json\r\nContent-Length: 2\r\n", "{}"), 400);
    assert_eq!(first_request(&service).0, battle, "no refused request started a battle");
}

#[test]
fn a_reconnecting_page_resumes_where_it_stopped() {
    let service = Service::start("resume", AgentKind::Heuristic, 8);
    let (battle, request) = first_request(&service);
    let before: Vec<Envelope> = service.events(None).take(3).collect();
    let resumed: Vec<Envelope> = service.events(Some(&format!("{battle}:0"))).take(2).collect();
    assert_eq!(resumed, before[1..]);
    let unknown = service.events(Some("gone:7")).next().expect("an event");
    assert_eq!(unknown, before[0]);
    service.choose(&battle, request, "default").expect("a choice");
    let next = service.new_battle(&battle).expect("a new battle").battle;
    let switched = service.events(Some(&format!("{battle}:4"))).next().expect("an event");
    assert_eq!((switched.battle, switched.sequence), (next, 0));
}

#[test]
fn stopping_closes_open_streams_and_is_repeatable() {
    let mut service = Service::start("stop", AgentKind::Heuristic, 2);
    let mut open: Vec<_> = (0..5).map(|_| service.events(None)).collect();
    for events in &mut open {
        events.next().expect("a first event");
    }
    let started = Instant::now();
    service.stop();
    service.stop();
    assert!(started.elapsed() < Duration::from_secs(5));
    for events in open {
        events.for_each(drop);
    }
    assert!(std::net::TcpStream::connect(service.address).is_err());
}

fn first_request(service: &Service) -> (String, u32) {
    service
        .events(None)
        .find_map(|envelope| match envelope.event {
            ServerEvent::Request { request, needs_choice: true, .. } => Some((envelope.battle, request)),
            _ => None,
        })
        .expect("a request")
}

fn first_team(events: &[Envelope]) -> String {
    events
        .iter()
        .find_map(|envelope| match &envelope.event {
            ServerEvent::Request { payload, .. } => Some(payload.clone()),
            _ => None,
        })
        .expect("a request")
}
