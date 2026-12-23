//! Looking back at a finished battle, from the table and from its saved record.

mod support;

use std::fs;
use std::io::BufRead;
use std::io::BufReader;
use std::process::Command;
use std::process::Stdio;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use pikapro::SideId;
use porygon::contract::Outcome;
use porygon_play::agents::AgentKind;
use porygon_play::agents::SeatedAgent;
use porygon_play::contract::ApiError;
use porygon_play::contract::ApiErrorCode;
use porygon_play::contract::CommandAccepted;
use porygon_play::contract::Envelope;
use porygon_play::contract::RecordStatus;
use porygon_play::contract::ReviewCommand;
use porygon_play::contract::ServerEvent;
use porygon_play::record::BattleRecord;
use porygon_play::record::Played;
use porygon_play::review::Reviewer;
use porygon_play::seeds::MatchSeed;
use porygon_play::session::Session;
use porygon_play::session::Setup;
use porygon_play::session::SubmitError;
use porygon_play::table::Table;
use support::Service;
use support::play_to_the_end;

/// The whole battle and its review, once every decision has been reviewed.
fn reviewed(service: &Service) -> Vec<Envelope> {
    let mut missing = None;
    let mut events = Vec::new();
    for envelope in service.events(None) {
        match &envelope.event {
            ServerEvent::ReviewStarted { decisions } => missing = Some(*decisions),
            ServerEvent::DecisionReviewed { .. } => missing = missing.map(|missing| missing - 1),
            ServerEvent::ReviewFailed { message } => panic!("{message}"),
            _ => {}
        }
        events.push(envelope);
        if missing == Some(0) {
            return events;
        }
    }
    panic!("the event stream closed during the review");
}

fn review(service: &Service, battle: &str) -> Result<CommandAccepted, ApiError> {
    service.post("/api/review", &ReviewCommand { battle: battle.into() })
}

fn opinions(events: &[Envelope]) -> Vec<&ServerEvent> {
    events
        .iter()
        .map(|envelope| &envelope.event)
        .filter(|event| matches!(event, ServerEvent::DecisionReviewed { .. }))
        .collect()
}

#[test]
fn a_finished_battle_is_reviewed_the_same_way_from_the_table_and_from_its_record() {
    let service = Service::start("review", AgentKind::Random, 23);
    let first = service.events(None).next().expect("an event").battle;
    let early = review(&service, &first).expect_err("the battle has just begun");
    assert_eq!(early.code, ApiErrorCode::Unavailable);

    let played = play_to_the_end(&service, 4);
    let ServerEvent::BattleEnded { record: RecordStatus::Verified { file }, .. } = &played.last().unwrap().event
    else {
        panic!("a verified battle");
    };
    review(&service, &first).expect("a review");
    review(&service, &first).expect("the same review");
    let refused = service.choose(&first, 1, "default").expect_err("the battle is over");
    assert_eq!(refused.code, ApiErrorCode::BattleOver);

    let events = reviewed(&service);
    let accepted: Vec<u32> = events
        .iter()
        .filter_map(|envelope| match envelope.event {
            ServerEvent::ChoiceAccepted { request } => Some(request),
            _ => None,
        })
        .collect();
    let opinions_live = opinions(&events);
    let mut last_turn = 0;
    for (event, answered) in opinions_live.iter().zip(&accepted) {
        let ServerEvent::DecisionReviewed { request, turn, opinion: Some(opinion) } = event else {
            panic!("an opinion on every choice of a random battle, not {event:?}");
        };
        assert_eq!(request, answered);
        assert!(*turn >= last_turn);
        last_turn = *turn;
        assert_eq!(opinion.options[0].margin, 0.0);
        for (index, option) in opinion.options.iter().enumerate() {
            assert!((0.0..=1.0).contains(&option.chance), "{option:?}");
            assert!(opinion.options[..index].iter().all(|other| other.choice != option.choice));
            assert!(option.faints.iter().all(|faint| faint.chance > 0.0 && faint.chance <= 1.0));
        }
        assert!(!opinion.disagrees || opinion.options.len() > 1);
    }
    assert_eq!(opinions_live.len(), accepted.len());

    the_program_serves_only_a_record_that_replays(file);
    let record = BattleRecord::read(file.as_ref()).expect("a record");
    let shown = Service::serve("shown", AgentKind::Random, |config| Table::open_record(config, record, file.clone()));
    let from_record = reviewed(&shown);
    assert_eq!(opinions(&from_record), opinions_live);
    let told = |events: &[Envelope]| -> Vec<ServerEvent> {
        events
            .iter()
            .map(|envelope| envelope.event.clone())
            .filter(|event| {
                matches!(event, ServerEvent::Update { .. } | ServerEvent::Request { .. } | ServerEvent::BattleEnded { .. })
            })
            .collect()
    };
    let without_clock = |events: Vec<ServerEvent>| -> Vec<ServerEvent> {
        events
            .into_iter()
            .map(|event| match event {
                ServerEvent::Update { lines } => ServerEvent::Update {
                    lines: lines.into_iter().filter(|line| !line.starts_with("|t:|")).collect(),
                },
                other => other,
            })
            .collect()
    };
    assert_eq!(without_clock(told(&from_record)), without_clock(told(&events)));
    shown.new_battle(&from_record[0].battle).expect("a new battle after a review");
}

fn the_program_serves_only_a_record_that_replays(file: &str) {
    let program = |file: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_porygon-play"));
        command.args(["review", file, "--no-open"]).stdout(Stdio::piped()).stderr(Stdio::piped());
        command.spawn().expect("the program starts")
    };
    let mut serving = program(file);
    let mut line = String::new();
    BufReader::new(serving.stdout.take().expect("piped output")).read_line(&mut line).expect("a line");
    serving.kill().expect("a running program");
    serving.wait().expect("an exit status");
    assert!(line.starts_with("Porygon Play: http://127.0.0.1:"), "{line}");

    let mut record = BattleRecord::read(file.as_ref()).expect("a record");
    record.turns += 1;
    let changed = format!("{file}.changed");
    fs::write(&changed, serde_json::to_string(&record).expect("JSON")).expect("a written record");
    let refused = program(&changed).wait_with_output().expect("an exit status");
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("the replay ended differently"));
}

/// Plays one battle to its end and returns each estimate of the first side's chance, and its score.
fn estimates(player: AgentKind, seed: u64) -> (Vec<f64>, f64) {
    let budget = Duration::from_secs(60);
    let setup = Setup {
        format: "gen9randomdoublesbattle".into(),
        names: ["You".into(), "Porygon".into()],
        seeds: MatchSeed(seed).battle_seeds(),
        teams: None,
    };
    let kinds = [player, AgentKind::Mastermind];
    let mut agents = [0, 1].map(|side| {
        let policy = kinds[side].policy(&setup.format, budget).expect("a policy");
        SeatedAgent::try_new(&setup.format, &setup.names[side], policy, seed * 2 + side as u64).expect("a seat")
    });
    let (mut session, first) = Session::start(&setup).expect("a battle");
    let mut unread = first.sides.map(|side| side.lines);
    while session.finished().is_none() {
        for side in SideId::BOTH {
            let lines = std::mem::take(&mut unread[side.index()]);
            let Some(choice) = agents[side.index()].read(&lines).expect("a readable channel") else { continue };
            let step = match session.submit(side, &choice) {
                Ok(step) | Err(SubmitError::Refused { step, .. }) => step,
                Err(broken) => panic!("{broken}"),
            };
            for (all, new) in unread.iter_mut().zip(step.sides) {
                all.extend(new.lines);
            }
        }
    }
    let finished = session.finished().expect("the end");
    let score = match finished.outcome {
        Outcome::P1 => 1.0,
        Outcome::P2 => 0.0,
        Outcome::Draw | Outcome::Aborted => 0.5,
    };
    let opponent = AgentKind::Mastermind.info(budget);
    let played =
        Played { battle: "calibration", started_unix: 0, seed: MatchSeed(seed), setup: &setup, opponent: &opponent };
    let record = BattleRecord::try_new(&played, &finished).expect("a record");
    let chances = Reviewer::new(&record)
        .expect("a reviewer")
        .filter_map(|reviewed| Some(f64::from(reviewed.expect("a review").opinion?.options[0].chance)))
        .collect();
    (chances, score)
}

/// Prints how often the first side won after estimates of each size. `PLAY_REVIEW_PLAYER` names the
/// agent that takes the place of the human.
#[test]
#[ignore = "measures for minutes"]
fn calibration() {
    let setting = |name: &str| std::env::var(name).ok();
    let number = |name: &str, usual: u64| setting(name).map_or(usual, |value| value.parse().expect("a number"));
    let (first, battles) = (number("PLAY_REVIEW_FIRST", 0), number("PLAY_REVIEW_BATTLES", 100));
    let player = setting("PLAY_REVIEW_PLAYER").map_or(AgentKind::Mastermind, |id| AgentKind::from_id(&id).expect("an agent"));
    let next = AtomicU64::new(first);
    let results: Vec<(Vec<f64>, f64)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..number("PLAY_REVIEW_THREADS", 4))
            .map(|_| {
                scope.spawn(|| {
                    let seeds = std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)));
                    seeds.take_while(|seed| *seed < first + battles).map(|seed| estimates(player, seed)).collect::<Vec<_>>()
                })
            })
            .collect();
        workers.into_iter().flat_map(|worker| worker.join().expect("a worker")).collect()
    });
    println!("estimate\tdecisions\tmean\twon");
    let all: Vec<(f64, f64)> =
        results.iter().flat_map(|(chances, score)| chances.iter().map(move |chance| (*chance, *score))).collect();
    let mean = |values: &mut dyn Iterator<Item = f64>, count: usize| values.sum::<f64>() / count as f64;
    for tenth in 0..10 {
        let low = f64::from(tenth) / 10.0;
        let within: Vec<_> =
            all.iter().filter(|(chance, _)| *chance >= low && (*chance < low + 0.1 || tenth == 9)).collect();
        let count = within.len();
        let estimate = mean(&mut within.iter().map(|(chance, _)| *chance), count);
        let won = mean(&mut within.iter().map(|(_, score)| *score), count);
        println!("{low:.1}\t{count}\t{estimate:.3}\t{won:.3}");
    }
    let error = mean(&mut all.iter().map(|(chance, score)| (chance - score).powi(2)), all.len());
    println!("{battles} battles, {} decisions, squared error {error:.3}", all.len());
}
