use anyhow::Result;
use battler::*;
use serde_json::json;

struct Fixture;

impl DataStore for Fixture {
    fn all_ability_ids(&self, _: &dyn Fn(&AbilityData) -> bool) -> Result<Vec<Id>> { unreachable!() }
    fn all_item_ids(&self, _: &dyn Fn(&ItemData) -> bool) -> Result<Vec<Id>> { unreachable!() }
    fn all_move_ids(&self, _: &dyn Fn(&MoveData) -> bool) -> Result<Vec<Id>> { unreachable!() }
    fn all_species_ids(&self, _: &dyn Fn(&SpeciesData) -> bool) -> Result<Vec<Id>> { unreachable!() }
    fn get_type_chart(&self) -> Result<TypeChart> { Ok(TypeChart::new()) }
    fn translate_alias(&self, _: ResourceType, _: &Id) -> Result<Option<Id>> { Ok(None) }
    fn get_clause(&self, _: &Id) -> Result<Option<ClauseData>> { Ok(None) }
    fn get_condition(&self, id: &Id) -> Result<Option<ConditionData>> {
        if !matches!(id.as_ref(), "switchout" | "switchin" | "update" | "playerchoice" | "faint") {
            return Ok(None);
        }
        Ok(Some(ConditionData {
            name: id.to_string(), condition_type: ConditionType::BuiltIn,
            no_copy: false, condition: Default::default(),
        }))
    }
    fn get_item(&self, _: &Id) -> Result<Option<ItemData>> { Ok(None) }

    fn get_ability(&self, id: &Id) -> Result<Option<AbilityData>> {
        if id != "inert" { return Ok(None); }
        Ok(Some(AbilityData {
            name: "Inert".into(), flags: Default::default(),
            effect: Default::default(), condition: Default::default(),
        }))
    }

    fn get_move(&self, id: &Id) -> Result<Option<MoveData>> {
        if id != "tap" { return Ok(None); }
        Ok(Some(MoveData {
            name: "Tap".into(), category: MoveCategory::Physical, primary_type: Type::Normal,
            accuracy: Accuracy::Exempt, damage: Some(90), pp: 10, target: MoveTarget::Normal,
            ..Default::default()
        }))
    }

    fn get_species(&self, id: &Id) -> Result<Option<SpeciesData>> {
        if id != "counter" { return Ok(None); }
        Ok(Some(serde_json::from_value(json!({
            "name":"Counter", "base_species":"Counter", "class":"Token", "color":"Red",
            "primary_type":"Normal", "abilities":["Inert"], "gender_ratio":255,
            "catch_rate":1, "egg_groups":[], "hatch_time":1, "height":1, "weight":1,
            "base_exp_yield":1, "leveling_rate":"Fast", "ev_yield":{}, "base_friendship":1,
            "base_stats":{"hp":60,"atk":60,"def":60,"spa":60,"spd":60,"spe":60},
            "evos":[], "formes":[], "cosmetic_formes":[], "required_moves":[],
            "required_items":[], "flags":[], "events":{}, "learnset":{}
        }))?))
    }
}

fn side(id: &str, speed: u16) -> SideData {
    let mon = MonData {
        name: id.into(), species: "Counter".into(), ability: "Inert".into(),
        moves: vec!["Tap".into()], level: 50, evs: StatTable { spe: speed, ..Default::default() },
        ..Default::default()
    };
    let player = PlayerData {
        id: id.into(), name: id.into(), team: TeamData { members: vec![mon], ..Default::default() },
        ..Default::default()
    };
    SideData { name: id.into(), players: vec![player] }
}

fn game(first: &str, second: &str, swapped: bool) -> Result<Vec<String>> {
    let options = CoreBattleOptions {
        seed: Some(37),
        side_1: if swapped { side("slow", 0) } else { side("fast", 200) },
        side_2: if swapped { side("fast", 200) } else { side("slow", 0) },
        format: FormatData { battle_type: BattleType::Singles, ..Default::default() },
        ..Default::default()
    };
    let settings = CoreBattleEngineOptions {
        auto_continue: false, log_time: false, validate_teams: true, ..Default::default()
    };
    let mut battle = PublicCoreBattle::new(options, &Fixture, settings)?;
    battle.start()?;
    battle.continue_battle()?;
    for turn in 1..=2 {
        assert_eq!(battle.turn(), turn);
        let request = battle.request_for_player(second)?.unwrap();
        assert_eq!(request.request_type(), RequestType::Turn);
        assert!(battle.set_player_choice(first, "move 7").is_err());
        battle.set_player_choice(first, "move 0")?;
        assert!(!battle.ready_to_continue()?);
        assert_eq!(battle.request_for_player(second)?, Some(request));
        battle.set_player_choice(second, "move 0")?;
        assert!(battle.ready_to_continue()?);
        battle.continue_battle()?;
    }
    assert!(battle.ended());
    let log: Vec<_> = battle.new_log_entries().map(str::to_owned).collect();
    assert!(!battle.has_new_log_entries());
    assert_eq!(battle.full_log().collect::<Vec<_>>(), log);
    assert_eq!(log.last().unwrap(), &format!("win|side:{}", u8::from(swapped)));
    Ok(log)
}

fn main() -> Result<()> {
    for swapped in [false, true] {
        let left = game("fast", "slow", swapped)?;
        let right = game("slow", "fast", swapped)?;
        assert_eq!(left, right);
        println!("swapped={swapped} two submission orders, {} identical log entries", left.len());
    }
    Ok(())
}
