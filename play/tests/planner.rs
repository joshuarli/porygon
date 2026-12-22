//! What the search opponent must get right in positions with a clear answer.

use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

use pikapro::Format;
use pikapro_rl::policy::Policy;
use pikapro_rl::policy::RandomPolicy;
use pikapro_teams::random_battle::RandomBattle;
use porygon_play::agents::SeatedAgent;
use porygon_play::planner::Planner;
use porygon_play::seeds::MatchSeed;
use porygon_play::session::Session;
use porygon_play::session::Setup;

const DOUBLES: &str = "gen9doublescustomgame@@@!Team Preview";
const RANDOM_DOUBLES: &str = "gen9randomdoublesbattle";

fn planner(budget: Duration) -> Planner {
    let dex = Format::by_id(RANDOM_DOUBLES).expect("a known format").dex;
    let teams = RandomBattle::for_format(RANDOM_DOUBLES).expect("a team generator");
    Planner::new(dex, teams, Arc::new(RandomPolicy), budget)
}

/// The first choice for `mine` against `foe`, by several differently seeded searches.
/// As in random battles, which the search takes for granted, a side has no two of a species and
/// levels are near 80.
fn first_choices(mine: &str, foe: &str) -> Vec<String> {
    let setup = Setup {
        format: DOUBLES.into(),
        names: ["You".into(), "Porygon".into()],
        seeds: MatchSeed(1).battle_seeds(),
        teams: Some([mine.into(), foe.into()]),
    };
    let (_, first) = Session::start(&setup).expect("a battle");
    let policy: Arc<dyn Policy> = Arc::new(planner(Duration::MAX));
    (0..5)
        .map(|seed| {
            let mut agent = SeatedAgent::try_new(DOUBLES, "You", Arc::clone(&policy), seed).expect("a seat");
            agent.read(&first.sides[0].lines).expect("a readable channel").expect("a choice")
        })
        .collect()
}

#[test]
fn the_search_spares_its_partner_and_ignores_immune_foes() {
    let garchomp = "Garchomp||lifeorb|roughskin|earthquake,dragonclaw|Jolly|,252,4,,,252||||80|";
    let heatran = "Heatran||leftovers|flashfire|flamethrower|Modest|252,,,252,4,||||80|";
    let blissey = "Blissey||leftovers|naturalcure|seismictoss|Bold|252,,252,,4,||||80|";
    let snorlax = "Snorlax||leftovers|thickfat|bodyslam|Careful|252,,4,,252,||||80|";
    let dragonite = "Dragonite||leftovers|innerfocus|dragonclaw|Adamant|252,252,,,4,||||80|";
    let salamence = "Salamence||leftovers|intimidate|dragonclaw|Adamant|252,252,,,4,||||80|";
    let weavile = "Weavile||lifeorb|pressure|lowkick,iceshard|Jolly|,252,4,,,252||||80|";
    for choice in first_choices(&format!("{garchomp}]{heatran}"), &format!("{blissey}]{snorlax}")) {
        assert!(choice.starts_with("move 2"), "Earthquake would knock out Heatran: {choice}");
    }
    for choice in first_choices(&format!("{weavile}]{garchomp}"), &format!("{dragonite}]{salamence}")) {
        assert!(choice.starts_with("move 2"), "Ice Shard does four times the damage: {choice}");
        assert!(choice.contains(", move 2"), "Earthquake cannot reach either foe: {choice}");
    }
}

#[test]
fn a_smaller_budget_makes_a_faster_choice() {
    let setup = Setup {
        format: RANDOM_DOUBLES.into(),
        names: ["You".into(), "Porygon".into()],
        seeds: MatchSeed(4).battle_seeds(),
        teams: None,
    };
    let (_, first) = Session::start(&setup).expect("a battle");
    let [hurried, unhurried] = [Duration::from_millis(1), Duration::MAX].map(|budget| {
        let policy = Arc::new(planner(budget));
        let mut agent = SeatedAgent::try_new(RANDOM_DOUBLES, "You", policy, 0).expect("a seat");
        let start = Instant::now();
        agent.read(&first.sides[0].lines).expect("a readable channel").expect("a choice");
        start.elapsed()
    });
    assert!(hurried * 4 < unhurried, "{hurried:?} against {unhurried:?}");
}
