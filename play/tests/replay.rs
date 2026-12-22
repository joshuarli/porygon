//! Recorded choices must play the same battle again.

use pikapro::SideId;
use porygon_play::seeds::MatchSeed;
use porygon_play::session;
use porygon_play::session::Session;
use porygon_play::session::Setup;

const TEAM: &str = "Dragapult||leftovers|clearbody|phantomforce,fly,protect,dragonclaw|Jolly|,252,4,,,252||||50|]\
    Snorlax||leftovers|thickfat|bodyslam,crunch,rest,curse|Careful|252,,4,,252,||||50|";

#[test]
fn a_two_turn_move_replays_from_the_choices_as_they_were_sent() {
    let setup = Setup {
        format: "gen9doublescustomgame@@@!Team Preview".into(),
        names: ["You".into(), "Porygon".into()],
        seeds: MatchSeed(6).battle_seeds(),
        teams: Some([TEAM.into(), TEAM.into()]),
    };
    let (mut battle, _) = Session::start(&setup).expect("a battle");
    for choice in ["move 1 +1, move 1 +2", "move 1, move 1 +2"] {
        for side in SideId::BOTH {
            battle.submit(side, choice).expect("a legal choice");
        }
    }
    while battle.finished().is_none() {
        for side in SideId::BOTH {
            if battle.waiting_for(side) {
                battle.submit(side, "default").expect("a default choice");
            }
        }
    }
    let finished = battle.finished().expect("a result");
    assert_eq!(finished.decisions[2].choice, "move 1, move 1 +2");
    assert_eq!(session::replay(&setup, &finished.decisions), Ok(finished));
}
