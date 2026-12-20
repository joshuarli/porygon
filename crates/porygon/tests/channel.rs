use pikapro::{Battle, BattleOptions, Choice, Format, Seed, SideId};
use pikapro_protocol::{Perspective, Renderer, extract_channel};

fn channel(side: SideId, changed: bool) -> Vec<String> {
    let fmt = Format::gen9_ou();
    let mut teams = SideId::BOTH.map(|_| pikapro::testing::sample_team(&fmt));
    if changed {
        let bench = &mut teams[side.foe().index()].sets[5];
        bench.item = None;
        bench.nature = pikapro::data::Nature::Bold;
        bench.moves[0] = fmt.dex.move_by_name("Crunch").unwrap();
    }
    let mut battle = Battle::new(fmt, teams, BattleOptions::new(Seed::fast(123))).unwrap();
    let perspective = Perspective::Player(side);
    let renderer = Renderer::new(battle.format(), perspective);
    let mut output = Vec::new();
    for step in 0..2 {
        let lines = renderer.log(battle.events());
        assert_eq!(lines, extract_channel(&renderer.raw(battle.events()), perspective));
        output.extend(lines);
        output.push(renderer.request_json(&battle.request_data(side)));
        if step == 0 {
            battle.drain_events().for_each(drop);
            for player in SideId::BOTH {
                battle.submit(player, Choice::team(&[0, 1, 2, 3, 4, 5])).unwrap();
            }
        }
    }
    output
}

#[test]
fn projected_preview_and_lead_do_not_reveal_bench_sets() {
    for side in SideId::BOTH {
        let original = channel(side, false);
        assert!(original.iter().any(|line| line.contains("teamPreview")));
        assert!(original.iter().any(|line| line.starts_with("|switch|")));
        assert_eq!(original, channel(side, true));
    }
}
