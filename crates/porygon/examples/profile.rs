use std::collections::HashSet;
use std::hint::black_box;
use std::time::{Duration, Instant};

use pikapro::{Battle, BattleOptions, Format, Seed};
use pikapro_view::{OwnOverlay, PlayerView, PublicTracker};
use porygon::{Manifest, Runner, Shard, Teams, agents::Heuristic, archive, contract::{Stream, stream_seed}};

fn main() -> Result<(), String> {
    let source = Teams::gen9ou_sets()?;
    let teams = |seed| -> Result<_, String> {
        Ok([source.generate(stream_seed(seed, Stream::Teams))?,
            source.generate(stream_seed(seed ^ porygon::teams::OPPONENT_MASK, Stream::Teams))?])
    };
    let roster = |team: &pikapro::Team| {
        let mut ids: Vec<_> = team.sets.iter().map(|s| s.species).collect();
        ids.sort();
        ids
    };
    let mut prior = HashSet::new();
    for seed in 72000..76096 {
        prior.insert(roster(&source.generate(seed)?));
    }
    for range in [8000000..8025000, 9000000..9010000, 12000000..12010000,
                  15000000..15000021, 16000000..16000024, 17000000..17000008,
                  18000000..18000002, 19000000..19000256, 20000000..20000024,
                  21000000..21000512, 22000000..22000256, 23000000..23003000,
                  24000000..24003000, 25000000..25003000, 26000000..26003000,
                  27000000..27000256, 28000000..28000256, 29000000..29000512,
                  30000000..30010000] {
        let mut split = HashSet::new();
        for seed in range.clone() {
            for team in teams(seed)? {
                let id = roster(&team);
                if prior.contains(&id) { return Err(format!("roster already used at {seed}")); }
                split.insert(id);
            }
        }
        println!("{} rosters from {}, no overlap with previous splits", split.len(), range.start);
        prior.extend(split);
    }
    for (train, test) in [
        (10000..11000, 4000000..4002000),
        (1000000..1100000, 6000000..6002000),
        (8000000..8025000, 9000000..9010000),
        (8000000..8025000, 12000000..12010000),
        (9000000..9010000, 12000000..12010000),
    ] {
        let mut training = HashSet::new();
        for seed in train {
            for team in teams(seed)? {
                training.insert(roster(&team));
            }
        }
        let tested = (test.end - test.start) * 2;
        for seed in test {
            for team in teams(seed)? {
                if training.contains(&roster(&team)) {
                    return Err(format!("overlapping species roster at {seed}"));
                }
            }
        }
        println!("{} training rosters, no overlap with {tested} evaluation rosters", training.len());
    }

    let dir = std::env::temp_dir().join(format!("profile-{}", std::process::id()));
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let manifest = Manifest::gen9ou("pikapro-teams:sets", "instrumented-heuristic");
    let runner = Runner::new([&Heuristic, &Heuristic]);
    let mut generation = Duration::ZERO;
    let mut simulation = Duration::ZERO;
    let mut observation = Duration::ZERO;
    let mut verification = Duration::ZERO;
    let mut storage = Duration::ZERO;
    let mut decisions = 0;
    for block in 0..8 {
        let start = 90000 + block * archive::BLOCK;
        let mut records = Vec::new();
        for seed in start..start + archive::BLOCK {
            let t = Instant::now();
            let pair = teams(seed)?;
            generation += t.elapsed();
            let game = runner.run(pair.clone(), seed, None)?;
            let t = Instant::now();
            let replay = runner.run(pair.clone(), seed, Some(&game.decisions))?;
            verification += t.elapsed();
            if game != replay {
                return Err(format!("replay drift at {seed}"));
            }
            let format = Format::gen9_ou();
            let mut tracker = PublicTracker::for_format(&format);
            let options = BattleOptions::new(Seed::fast(stream_seed(seed, Stream::Battle)));
            let mut battle = Battle::new(format, pair, options).map_err(|e| e.to_string())?;
            for d in &game.decisions {
                let t = Instant::now();
                for e in battle.drain_events() {
                    tracker.apply(&e);
                }
                let own = OwnOverlay::from_request(&battle.request_data(d.side));
                black_box(PlayerView::new(d.side, &tracker, &own));
                black_box(pikapro::legal::shown_actions(&battle, d.side, &own.revealed()));
                observation += t.elapsed();
                let choice = pikapro_protocol::parse_choice_for(&battle, d.side, &d.choice, &[])
                    .map_err(|e| format!("choice: {e:?}"))?;
                let t = Instant::now();
                battle.submit(d.side, choice).map_err(|e| e.to_string())?;
                simulation += t.elapsed();
                decisions += 1;
            }
            records.push(Shard::new(&manifest, seed, false, game.outcome, game.turns, game.decisions));
        }
        let t = Instant::now();
        archive::ensure_block(&dir, &manifest, start, archive::BLOCK, |s| Ok(records[(s - start) as usize].clone()))?;
        storage += t.elapsed();
    }
    std::fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    println!("1024 games {decisions} decisions {generation:?} generation {simulation:?} submit {observation:?} observations {verification:?} replay {storage:?} storage");
    Ok(())
}
