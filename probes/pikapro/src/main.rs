#![forbid(unsafe_code)]

use std::process::ExitCode;

use pikapro::{
    Battle, BattleOptions, BattleResult, BattleRng, Choice, Format, Progress, Request, Seed, SideId,
    SlotAction, Team,
};
use pikapro_protocol::{Perspective, Renderer, format_choice, import_sheet, parse_choice_for};
mod batch;
#[cfg(feature = "oracle")]
mod oracle;
use pikapro_validate::{SetInfo, check_preset};

const DONOR: &str = "bd86e0728a719207e564e6a3e05baf08c35d5f27";
const ORACLE: &str = "7aa073fb2e466ad984fa24619312f87e42543a46";
const FORMAT: &str = "gen9ou";
const FIXTURES: [&str; 2] = [include_str!("../fixtures/side-1.txt"), include_str!("../fixtures/side-2.txt")];
const MAX_REQUESTS: u32 = 2048;
const MAX_CHOICES: usize = 720; // All orderings of a six-member team.

type Fail<T> = Result<T, String>;

fn validate(source: &str) -> Fail<Team> {
    let fmt = Format::gen9_ou();
    let sheet = import_sheet(source, &fmt).map_err(|e| format!("import: {e}"))?;
    if sheet.team.sets.len() != 6 {
        return Err("fixture must contain exactly six sets".into());
    }
    let info: Vec<_> = sheet.team.sets.iter().zip(&sheet.extras)
        .map(|(set, extra)| SetInfo::new(set, &extra.name, extra.shiny)).collect();
    let checked = check_preset(&fmt, &sheet.team, &info);
    if !checked.messages.is_empty() {
        return Err(format!("donor legality: {}", checked.messages.join("; ")));
    }
    Ok(checked.team)
}

fn seed(value: u16) -> Seed {
    Seed::ShowdownGen5([1, 2, 3, value])
}

fn battle(teams: [Team; 2], value: u16) -> Fail<Battle> {
    Battle::new(Format::gen9_ou(), teams, BattleOptions::new(seed(value)))
        .map_err(|e| format!("start: {e}"))
}

#[derive(Debug, PartialEq, Eq)]
struct Observation {
    public: Vec<String>,
    request: String,
}

// Explicitly select the spectator projection, and then only the requested
// player's private request. Never pass Battle, its RNG or opponent requests
// to a policy; this tiny policy only receives legal actions.
fn observe(game: &Battle, side: SideId) -> Observation {
    let public = Renderer::new(game.format(), Perspective::Spectator).log(game.events());
    let request = Renderer::new(game.format(), Perspective::Player(side))
        .request_json(&game.request_data(side));
    Observation { public, request }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Action {
    request: u32,
    side: SideId,
    choice: String,
}

#[derive(Debug, PartialEq, Eq)]
struct Run {
    actions: Vec<Action>,
    result: BattleResult,
    public: Vec<String>,
    players: [Vec<String>; 2],
}

fn choose(legal: &[Choice], request: Request, rng: &mut BattleRng) -> Option<Choice> {
    // A cheap deterministic fixture policy, not a competitive agent: avoid
    // voluntary switches where a move exists, then use an independent RNG.
    if request == Request::Move {
        let moves: Vec<_> = legal.iter()
            .filter(|a| matches!(a, Choice::Actions([SlotAction::Move { .. }, _])))
            .collect();
        if !moves.is_empty() {
            return Some(*moves[rng.random(moves.len() as u32) as usize]);
        }
    }
    (!legal.is_empty()).then(|| legal[rng.random(legal.len() as u32) as usize])
}

fn run(teams: [Team; 2], value: u16, replay: Option<&[Action]>) -> Fail<Run> {
    run_with_policy_sides(teams, value, replay, SideId::BOTH)
}

fn run_with_policy_sides(
    teams: [Team; 2],
    value: u16,
    replay: Option<&[Action]>,
    policy_sides: [SideId; 2],
) -> Fail<Run> {
    let mut game = battle(teams, value)?;
    // Separate streams per side and from the simulator; no future chance
    // state is exposed in the policy interface or observation.
    let mut policy = SideId::BOTH.map(|side| {
        BattleRng::new(Seed::fast(0x50_4f_52 ^ (u64::from(value) << 8) ^ policy_sides[side.index()].index() as u64))
    });
    let mut actions = Vec::new();
    for request in 1..=MAX_REQUESTS + 1 {
        if let Some(result) = game.result() {
            if replay.is_some_and(|all| actions.len() != all.len()) {
                return Err("replay has trailing choices after terminal state".into());
            }
            return Ok(Run {
                actions, result,
                public: observe(&game, SideId::P1).public,
                players: SideId::BOTH.map(|side| {
                    Renderer::new(game.format(), Perspective::Player(side)).log(game.events())
                }),
            });
        }
        if request > MAX_REQUESTS {
            break;
        }
        // Take the masks before either commitment; never treat a forced
        // replacement as two choices or a completed choice as a new request.
        let pending = SideId::BOTH.map(|side| game.request(side) != Request::Wait);
        let required = pending.iter().filter(|&&p| p).count();
        if required == 0 {
            return Err("nonterminal battle without a requesting side".into());
        }
        let mut submitted = 0;
        for side in SideId::BOTH.into_iter().filter(|s| pending[s.index()]) {
            let legal = game.legal_actions(side);
            let (choice, encoded) = if let Some(all) = replay {
                let record = all.get(actions.len()).ok_or("replay ends before a required choice")?;
                if record.request != request || record.side != side {
                    return Err("replay choice belongs to another request or side".into());
                }
                let choice = parse_choice_for(&game, side, &record.choice, &[])
                    .map_err(|e| format!("decode choice: {e:?}"))?;
                if format_choice(&choice, 1) != record.choice {
                    return Err("non-canonical replay choice".into());
                }
                (choice, record.choice.clone())
            } else {
                let candidates = legal.joint();
                if candidates.len() > MAX_CHOICES {
                    return Err("decision exceeds the fixture action cap".into());
                }
                let choice = choose(&candidates, game.request(side), &mut policy[side.index()])
                    .ok_or("request has no legal choice")?;
                (choice, format_choice(&choice, 1))
            };
            if !legal.is_legal(&choice) {
                return Err("illegal choice refused before submission".into());
            }
            let progress = game.submit(side, choice).map_err(|e| format!("submit: {e:?}"))?;
            actions.push(Action { request, side, choice: encoded });
            submitted += 1;
            let expected = if submitted == required { Progress::Resolved } else { Progress::Waiting };
            if progress != expected {
                return Err("unexpected advancement before all required choices".into());
            }
        }
    }
    Err("fixture request budget exceeded; not a completed battle".into())
}

fn teams() -> Fail<[Team; 2]> {
    Ok([validate(FIXTURES[0])?, validate(FIXTURES[1])?])
}

fn audit() -> Fail<()> {
    let teams = teams()?;
    println!("porygon-probe-v0 status=experimental qualified=0 format={FORMAT} donor={DONOR} oracle_candidate={ORACLE}");
    for value in [4, 9, 37, 105] {
        let first = run(teams.clone(), value, None)?;
        let replayed = run(teams.clone(), value, Some(&first.actions))?;
        if first != replayed {
            return Err(format!("side-channel or result replay drift at seed {value}"));
        }
        println!(
            "seed={value} decisions={} turns={} outcome={:?} end={:?}",
            first.actions.len(), first.result.turns, first.result.winner, first.result.reason,
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [] => audit(),
        [command] if command == "audit" => audit(),
        [command, first_seed, pairs, workers] if command == "batch" => batch::command(first_seed, pairs, workers),
        #[cfg(feature = "oracle")]
        [command, seed] if command == "scenario" => {
            seed.parse::<u16>().map_err(|_| "expected a 16-bit unsigned seed".into()).and_then(|value| {
                let first = run(teams()?, value, None)?;
                println!("{}", oracle::input(value, &first.actions)?);
                Ok(())
            })
        }
        #[cfg(feature = "oracle")]
        [command, seed, trace] if command == "compare" => {
            seed.parse::<u16>().map_err(|_| "expected a 16-bit unsigned seed".into())
                .and_then(|value| oracle::compare_file(value, trace))
        }
        _ => Err("usage: porygon-pikapro-probe [audit | batch FIRST_SEED PAIRS WORKERS] or enable oracle for scenario SEED / compare SEED TRACE".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("porygon probe: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legal_fixture_and_real_replay() {
        let teams = teams().unwrap();
        let first = run(teams.clone(), 4, None).unwrap();
        assert_eq!(first, run(teams.clone(), 4, Some(&first.actions)).unwrap());
        assert!(!first.actions.is_empty());
        assert!(first.actions.iter().any(|a| a.choice.starts_with("move ")));
        assert!(first.public.iter().any(|line| line.starts_with("|faint|")));
        assert!(run(teams.clone(), 4, Some(&first.actions[..1])).unwrap_err().contains("ends before"));
        let mut wrong = first.actions.clone();
        wrong[0].request += 1;
        assert!(run(teams.clone(), 4, Some(&wrong)).unwrap_err().contains("another request"));
        let mut wrong = first.actions.clone();
        wrong[0].choice = "team 111111".into();
        assert!(run(teams.clone(), 4, Some(&wrong)).is_err());
        let mut trailing = first.actions.clone();
        trailing.push(trailing[0].clone());
        assert!(run(teams, 4, Some(&trailing)).unwrap_err().contains("trailing"));
    }

    #[test]
    fn cloned_branch_does_not_change_original_choice_or_view() {
        let original = battle(teams().unwrap(), 4).unwrap();
        let before = observe(&original, SideId::P1);
        let mut left = original.clone();
        let mut right = original.clone();
        let natural = Choice::team(&[0, 1, 2, 3, 4, 5]);
        let swapped = Choice::team(&[1, 0, 2, 3, 4, 5]);
        left.submit(SideId::P1, natural).unwrap();
        right.submit(SideId::P1, swapped).unwrap();
        left.submit(SideId::P2, natural).unwrap();
        right.submit(SideId::P2, natural).unwrap();

        assert_ne!(observe(&left, SideId::P1), observe(&right, SideId::P1));
        assert_eq!(observe(&original, SideId::P1), before);
        assert_eq!(original.request(SideId::P1), Request::TeamPreview { bring: 6 });
        assert!(original.legal_actions(SideId::P1).is_legal(&natural));
    }

    #[test]
    fn donor_rejects_invalid_team() {
        let illegal = FIXTURES[0].replacen("- Earthquake", "- Spore", 1);
        assert!(validate(&illegal).unwrap_err().contains("Spore"));
        assert!(validate("").is_err());
    }

    #[test]
    fn unrevealed_opponent_item_cannot_change_request_or_public_log() {
        let clean = teams().unwrap();
        let mut changed = clean.clone();
        changed[1] = validate(&FIXTURES[1].replace("Primarina @ Leftovers", "Primarina @ Covert Cloak"))
            .unwrap();
        let mut one = battle(clean, 4).unwrap();
        let mut two = battle(changed, 4).unwrap();
        for stage in 0..2 {
            assert_eq!(observe(&one, SideId::P1), observe(&two, SideId::P1), "stage {stage}");
            assert_ne!(observe(&one, SideId::P2).request, observe(&two, SideId::P2).request, "stage {stage}");
            assert_eq!(one.legal_actions(SideId::P1).joint(), two.legal_actions(SideId::P1).joint());
            if stage == 0 {
                for game in [&mut one, &mut two] {
                    for side in SideId::BOTH {
                        game.submit(side, Choice::team(&[0, 1, 2, 3, 4, 5])).unwrap();
                    }
                }
            }
        }
    }
}
