use pikapro::{Format,Gimmick,MAX_MOVES,TeamPreview,data::to_id};
use pikapro_validate::{TeamRule,ValidationFormat,rules::{Sign,Tag,Target}};

fn main() {
    let f = ValidationFormat::gen9_ou();
    let b = Format::gen9_ou();
    assert_eq!(f.id,b.id);
    assert_eq!(f.dex.name,b.dex.name);
    assert_eq!(f.legality.name,f.dex.name);
    assert_eq!(f.dex.name,format!("gen{}",f.generation));
    assert!(!f.champions_mod && !b.random_teams);
    assert_eq!(b.team_size,(f.min_team_size,f.max_team_size));
    assert_eq!(b.obtainable_abilities,f.obtainable_abilities);
    assert_eq!(b.gimmicks.contains(Gimmick::Terastallize),!f.terastal_clause);
    assert_eq!(b.team_preview,TeamPreview::All);
    assert_eq!(f.team_rules,[TeamRule::Obtainable,TeamRule::SpeciesClause,TeamRule::NicknameClause]);
    assert!(f.set_rules.is_empty());
    let number = |n:Option<u16>| n.map_or_else(String::new,|n| n.to_string());
    println!("{}\t{}\t{}\t{}\t\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
             f.name,f.dex.name,f.min_team_size,f.max_team_size,f.min_level,f.max_level,f.default_level,
             number(f.adjust_level),number(f.adjust_level_down),number(f.ev_limit),f.min_source_gen,MAX_MOVES);
    for (name,enabled) in [
        ("obtainablemoves",f.obtainable_moves), ("obtainableabilities",f.obtainable_abilities),
        ("obtainableformes",f.obtainable_formes), ("obtainablemisc",f.obtainable_misc),
        ("teampreview",b.team_preview.shown()), ("endlessbattleclause",b.endless_battle_clause),
        ("speciesclause",b.clauses.species), ("itemclause",b.clauses.item),
        ("sleepclausemod",b.sleep_clause_mod), ("terastalclause",f.terastal_clause),
    ] { println!("{name}\t{enabled}"); }
    for hook in f.team_rules { println!("onValidateTeam\t{}",to_id(&format!("{hook:?}"))); }
    for rule in f.rules {
        assert_eq!(rule.sign,Sign::Ban);
        let key = match rule.target {
            Target::Unreleased => "unreleased".into(),
            Target::Tag(Tag::Nonexistent) => "nonexistent".into(),
            Target::Tag(t) => format!("tag:{}",to_id(t.name())),
            Target::Move(m) => format!("move:{}",to_id(f.dex.move_(m).name)),
            Target::Item(i) => format!("item:{}",to_id(f.dex.item(i).name)),
            Target::Ability(a) => format!("ability:{}",to_id(f.dex.ability(a).name)),
            other => panic!("unrecognized OU rule {other:?}"),
        };
        println!("-{key}\t{}",rule.source);
    }
    for (sign,tag) in f.tag_rules() {
        assert_eq!(sign,Sign::Ban);
        println!("-\t{}",to_id(tag.name()));
    }
}
