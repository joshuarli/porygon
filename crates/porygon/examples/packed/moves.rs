use super::{Format,Heuristic,Registration,commands,continue_game,replay};
use porygon::{Teams,teams::export_team};

fn registration(picks:[(u64,usize);6]) -> Registration {
    let source = Teams::gen9ou_sets().unwrap();
    let sets = picks.into_iter().map(|(seed,slot)|source.generate(seed).unwrap().sets[slot-1].clone()).collect();
    let text = export_team(&pikapro::Team::new(sets));
    let format = Format::gen9_ou();
    let packed = Registration::pack(&text,&format).unwrap();
    Registration::packed(&packed,&format).unwrap()
}

fn teams() -> [Registration;2] {
    [
        registration([(6022,2),(6110,6),(6000,5),(6117,1),(6067,1),(6067,3)]),
        registration([(6002,1),(6001,4),(6048,1),(6028,5),(6191,2),(6012,2)]),
    ]
}

fn check(seed:u64, count:usize, effects:&[&str]) {
    let teams = teams();
    let path = format!("{}/tests/fixtures/moves-v1/{seed}.commands",env!("CARGO_MANIFEST_DIR"));
    let original = std::fs::read_to_string(path).unwrap();
    let prefix = original.lines().take(count).collect::<Vec<_>>().join("\n");
    let completed = continue_game(&teams,seed,[&Heuristic,&Heuristic],&prefix).unwrap();
    assert_eq!(commands(&completed),original);
    let (restored,log) = replay(&teams,seed,&original).unwrap();
    assert_eq!(completed,restored);
    let mut lines = log.lines();
    for effect in effects {
        assert!(lines.any(|line|line==*effect),"{seed} missing {effect}");
    }
}

#[test]
fn tailwind_boosts_wind_rider_and_the_drum_consumes_the_berry_before_tera() {
    check(7000,6,&[
        "|-sidestart|p2: p2|move: Tailwind",
        "|-ability|p2a: Shiftry|Wind Rider|boost",
        "|-boost|p2a: Shiftry|atk|1",
        "|-setboost|p1a: Eiscue|atk|6|[from] move: Belly Drum",
        "|-enditem|p1a: Eiscue|Sitrus Berry|[eat]",
        "|-heal|p1a: Eiscue|75/100|[from] item: Sitrus Berry",
        "|-terastallize|p1a: Eiscue|Water",
        "|-activate|p1a: Eiscue|ability: Ice Face",
    ]);
}

#[test]
fn court_change_moves_web_and_can_also_fail_before_sacred_fire() {
    check(7001,6,&[
        "|-sidestart|p1: p1|move: Sticky Web",
        "|move|p1a: Cinderace|Court Change|p1a: Cinderace",
        "|-swapsideconditions",
        "|-activate|p2a: Shiftry|move: Sticky Web",
        "|-unboost|p2a: Shiftry|spe|1",
    ]);
    check(7006,4,&[
        "|-terastallize|p2a: Entei|Fire",
        "|move|p1a: Cinderace|Court Change||[still]",
        "|-fail|p1a: Cinderace",
        "|move|p2a: Entei|Sacred Fire|p1a: Cinderace",
        "|-damage|p1a: Cinderace|0 fnt",
    ]);
}

#[test]
fn endeavor_after_substitute_and_a_repeated_rain_dance() {
    check(7002,6,&[
        "|-damage|p1a: Luvdisc|76/100",
        "|-weather|RainDance",
        "|move|p1a: Luvdisc|Endeavor|p2a: Kingdra",
        "|-damage|p2a: Kingdra|75/100",
        "|move|p2a: Kingdra|Rain Dance||[still]",
        "|-fail|p2a: Kingdra",
    ]);
}

#[test]
fn healing_wish_waits_for_the_replacement_and_morning_sun_caps_at_full() {
    check(7003,9,&[
        "|-damage|p1a: Iron Moth|92/100",
        "|move|p1a: Indeedee|Healing Wish|p1a: Indeedee",
        "|faint|p1a: Indeedee",
        "|move|p2a: Espeon|Alluring Voice|p1: Indeedee|[notarget]",
        "|-heal|p1a: Iron Moth|100/100|[from] move: Healing Wish",
    ]);
    check(7004,6,&[
        "|move|p2a: Espeon|Morning Sun|p2a: Espeon",
        "|-heal|p2a: Espeon|96/100",
        "|move|p1a: Iron Moth|Morning Sun|p1a: Iron Moth",
        "|-heal|p1a: Iron Moth|100/100",
    ]);
}

#[test]
fn mirror_coat_returns_special_damage() {
    check(7005,4,&[
        "|move|p1a: Iron Moth|Energy Ball|p2a: Araquanid",
        "|-damage|p2a: Araquanid|73/100",
        "|move|p2a: Araquanid|Mirror Coat|p1a: Iron Moth",
        "|-damage|p1a: Iron Moth|38/100",
    ]);
}

#[test]
fn switcheroo_trades_both_items_and_locks_sunny_day() {
    let wrong = ">p1 team 612345\n>p2 team 512346\n>p1 move 3\n>p2 move 1\n>p1 move 2\n>p2 move 2";
    assert!(continue_game(&teams(),7007,[&Heuristic,&Heuristic],wrong).is_err());
    check(7007,4,&[
        "|move|p1a: Persian|Switcheroo|p2a: Victreebel",
        "|-item|p2a: Victreebel|Choice Band|[from] move: Switcheroo",
        "|-item|p1a: Persian|Life Orb|[from] move: Switcheroo",
        "|-weather|SunnyDay",
        "|move|p2a: Victreebel|Sunny Day||[still]",
        "|-fail|p2a: Victreebel",
    ]);
}
