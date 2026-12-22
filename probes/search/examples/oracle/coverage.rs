use super::{BattleEvent, Format, Game, Manifest, Path, Result, SideId, Teams, archive, batch, hex, interrupt};
use pikapro::{data::{AbilityId,ItemId,MoveId,SpeciesId},
    event::{Cause,DamageSource,EffectName,HealSource,MoveFrom}};
use pikapro_view::{MoveOutcome,PublicTracker,TurnAction,TurnRecord};
use porygon::{agent::Agent,agents::Heuristic};
use std::{collections::BTreeMap,io::{self,Write}};

const RECEIPTS: &str = include_str!("../../evidence/oracle/million.tsv");
const FIRST: u64 = 589824000;
const GAMES: u64 = 1000000;

#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
enum Entry {
    Species(SpeciesId),
    Move(MoveId),
    Item(ItemId),
    Ability(AbilityId),
}

impl From<EffectName> for Entry {
    fn from(name: EffectName) -> Self {
        match name {
            EffectName::Ability(id) => Self::Ability(id),
            EffectName::Item(id) => Self::Item(id),
            EffectName::Move(id) => Self::Move(id),
        }
    }
}

#[derive(Default)]
struct Count {
    occurrences: u64,
    games: u64,
    first: u64,
    turn: u16,
    last: Option<u64>,
}

#[derive(Default)]
struct Inventory(BTreeMap<(Entry,&'static str),Count>);

impl Inventory {
    fn add(&mut self, entry: Entry, event: &'static str, seed: u64, turn: u16) {
        let c = self.0.entry((entry,event)).or_default();
        if c.last!=Some(seed) {
            if c.last.is_none() {
                c.first=seed;
                c.turn=turn;
            }
            c.games+=1;
            c.last=Some(seed);
        }
        c.occurrences+=1;
    }

    fn result(&mut self, row: &TurnRecord, seed: u64, turn: u16) {
        if row.action!=TurnAction::Move { return; }
        let Some(move_id) = row.move_id else { return; };
        let mut observe = |tag|self.add(Entry::Move(move_id),tag,seed,turn);
        match row.outcome {
            MoveOutcome::Protected => observe("protected"),
            MoveOutcome::Miss => observe("missed"),
            MoveOutcome::Fail => observe("failed"),
            MoveOutcome::Immune => observe("immune"),
            MoveOutcome::Hit if row.dealt[0]>0 => observe("damage"),
            MoveOutcome::Hit => observe("no_recorded_damage"),
            _ => observe("unclassified"),
        }
        if row.hits>1 { observe("multiple_hits"); }
        if row.crit { observe("critical"); }
    }

    fn event(&mut self, event: &BattleEvent, seed: u64, turn: u16) {
        use BattleEvent::*;
        let mut observe = |entry,tag|self.add(entry,tag,seed,turn);
        match *event {
            Switch {actor,..} | Drag {actor,..} => observe(Entry::Species(actor.species),"entered"),
            Terastallize {actor,..} => observe(Entry::Species(actor.species),"tera"),
            Replace {species,..} => observe(Entry::Species(species),"revealed"),
            Move {move_id,from,..} => {
                observe(Entry::Move(move_id),"announced");
                match from {
                    Some(MoveFrom::Ability(id)) => observe(Entry::Ability(id),"called_move"),
                    Some(MoveFrom::Move(id)) => observe(Entry::Move(id),"called_move"),
                    Some(MoveFrom::LockedMove) => observe(Entry::Move(move_id),"locked"),
                    None => {}
                }
            }
            ItemShow {item,cause,..} => {
                observe(Entry::Item(item),"shown");
                if let Some(c) = cause { observe(c.effect.into(),"show_item"); }
            }
            ItemEnd {item,from,..} => {
                observe(Entry::Item(item),"ended");
                if let Some(e) = from { observe(e.into(),"end_item"); }
            }
            AbilityShow {ability,cause,..} => {
                observe(Entry::Ability(ability),"shown");
                if let Some(c) = cause { observe(c.effect.into(),"show_ability"); }
            }
            ActivateSource {ability,..} => observe(Entry::Ability(ability),"activation"),
            Damage {source:DamageSource::Effect(c),..} => observe(c.effect.into(),"effect_damage"),
            Damage {source:DamageSource::MoveEffect {move_id,..} | DamageSource::MoveCondition(move_id),..} =>
                observe(Entry::Move(move_id),"effect_damage"),
            Heal {source:HealSource::Effect(c),..} | HealFromSilent {cause:c,..} => observe(c.effect.into(),"healing"),
            BoostFrom {cause,..} | SetBoostFrom {cause,..} | ClearBoostFrom {cause,..}
                | CopyBoostFrom {cause,..} => observe(cause.effect.into(),"stages"),
            StatusFrom {cause,..} => observe(cause.effect.into(),"status"),
            CureStatusFrom {cause,..} => observe(cause.effect.into(),"cure"),
            ImmuneFrom {cause,..} => observe(cause.effect.into(),"immunity"),
            FailFrom {cause,..} | FailBy {cause,..} => observe(cause.effect.into(),"failure"),
            WeatherFrom {cause,..} | FieldStartFrom {cause,..} => observe(cause.effect.into(),"field"),
            ActivateEffect {effect,..} => observe(effect.into(),"activation"),
            Block {effect,..} | CantFrom {effect,..} => observe(effect.into(),"block"),
            FormeChange {cause:Some(c),..} | FormeChangeSilent {cause:c,..}
                | TransformFrom {cause:c,..} | TypeChangeFrom {cause:c,..} => observe(c.effect.into(),"form_or_type"),
            StartFrom {cause,..} => observe(cause.effect.into(),"start"),
            EffectStartEnd {cause,effect,start,..} => {
                let tag = if start { "start" } else { "end" };
                if let Some(e) = effect { observe(e.into(),tag); }
                if let Some(Cause {effect:source,..}) = cause && effect!=Some(source) {
                    observe(source.into(),tag);
                }
            }
            _ => {}
        }
    }

    fn finish(&mut self, row: &TurnRecord, moves: &mut Vec<MoveId>, seed: u64, turn: u16) -> Result<()> {
        if row.action==TurnAction::Move {
            let index = moves.iter().position(|&m|Some(m)==row.move_id)
                .ok_or_else(||format!("unmatched move record at {seed} turn {turn}"))?;
            moves.swap_remove(index);
            self.result(row,seed,turn);
        }
        for id in moves.drain(..) { self.add(Entry::Move(id),"outside_turn_record",seed,turn); }
        Ok(())
    }

    fn visit(&mut self, game: &Game, seed: u64) -> Result<usize> {
        for team in &game.scenario.teams {
            for member in &team.sets {
                self.add(Entry::Species(member.species),"registered",seed,0);
                self.add(Entry::Ability(member.ability),"registered",seed,0);
                if let Some(item) = member.item { self.add(Entry::Item(item),"registered",seed,0); }
                for &m in &member.moves { self.add(Entry::Move(m),"registered",seed,0); }
            }
        }
        let mut turn = 0;
        let mut tracker = PublicTracker::for_format(&game.scenario.format);
        let mut replacements = 0;
        let mut pending = [Vec::new(),Vec::new()];
        for event in game.replay.battle.events() {
            match *event {
                BattleEvent::Switch {actor,..} | BattleEvent::Drag {actor,..} => {
                    let side = actor.pos.side;
                    self.finish(&tracker.side(side).this_turn[0],&mut pending[side.index()],seed,turn)?;
                }
                BattleEvent::Move {user,move_id,..} => pending[user.pos.side.index()].push(move_id),
                _ => {}
            }
            tracker.apply(event);
            if let BattleEvent::Turn {turn:next} = event {
                for side in SideId::BOTH {
                    self.finish(&tracker.side(side).last_turn[0],&mut pending[side.index()],seed,turn)?;
                }
                turn=*next;
            }
            replacements+=usize::from(matches!(event,BattleEvent::Replace {..}));
            self.event(event,seed,turn);
        }
        for side in SideId::BOTH {
            self.finish(&tracker.side(side).this_turn[0],&mut pending[side.index()],seed,turn)?;
        }
        Ok(replacements)
    }

    fn write(&self, mut dest: impl Write) -> io::Result<()> {
        let dex = Format::gen9_ou().dex;
        writeln!(dest,"kind\tid\tname\tevent\toccurrences\tgames\tfirst_seed\tturn")?;
        for (&(entry,event),c) in &self.0 {
            let (kind,id,name) = match entry {
                Entry::Move(id) => ("move",id.0,dex.move_(id).name),
                Entry::Ability(id) => ("ability",id.0,dex.ability(id).name),
                Entry::Item(id) => ("item",id.0,dex.item(id).name),
                Entry::Species(id) => ("species",id.0,dex.species(id).name),
            };
            writeln!(dest,"{kind}\t{id}\t{name}\t{event}\t{}\t{}\t{}\t{}",c.occurrences,c.games,c.first,c.turn)?;
        }
        dest.flush()
    }
}

fn validate(line: &str, first: u64, size: u64, digest: &str, totals: &[u64;17]) -> Result<()> {
    let values = line.split('\t').collect::<Vec<_>>();
    if values.len()!=23 || values[21]!=digest { return Err("wrong coverage manifest".into()); }
    let counts = values[..21].iter().map(|s| s.parse::<u64>()).collect::<std::result::Result<Vec<_>,_>>()
        .map_err(|_| "invalid comparison counts")?;
    if counts[..4]!=[first,size,size,0] || counts[4..]!=*totals {
        return Err(format!("differential totals changed at {first}: {totals:?}"));
    }
    Ok(())
}

pub(super) fn run(input: &Path) -> Result<()> {
    let mut slices = RECEIPTS.lines().skip(1);
    let source = Teams::gen9ou_sets()?;
    let mut manifest = Manifest::gen9ou("pikapro-teams:sets",Heuristic.name());
    let mut table = Inventory::default();
    let mut totals = [0;17];
    let mut first = FIRST;
    let mut seed = FIRST;
    let games = archive::visit(input,|tape,_| {
        if interrupt::pending() { return Err("interrupted".into()); }
        if seed==FIRST { manifest=manifest.clone().for_replay(tape.manifest_hash)?; }
        if seed>=FIRST+GAMES { return Err("unexpected extra match".into()); }
        let game = batch::replay(&source,tape,&manifest,seed).map_err(|e|format!("seed {seed}: {e}"))?;
        let replacements = table.visit(&game,seed)?;
        for (n,x) in totals.iter_mut().zip(batch::counts(&game,tape,replacements)) { *n+=x as u64; }
        seed+=1;
        if seed-first==4096 || seed==FIRST+GAMES {
            validate(slices.next().ok_or("missing differential receipt")?,first,seed-first,&hex(&manifest.hash()),&totals)?;
            first=seed;
            totals.fill(0);
        }
        if (seed-FIRST).is_multiple_of(32768) { eprintln!("verified {} games",seed-FIRST); }
        Ok(())
    })?;
    if games!=GAMES || slices.next().is_some() { return Err("incomplete coverage corpus".into()); }
    table.write(io::BufWriter::new(io::stdout().lock())).map_err(|e|e.to_string())
}

#[test]
fn every_native_count_and_the_differential_window_must_match() {
    let line = RECEIPTS.lines().nth(1).unwrap();
    let row = line.split('\t').collect::<Vec<_>>();
    let counts: [u64;17] = std::array::from_fn(|i|row[i+4].parse().unwrap());
    assert!(validate(line,FIRST,4096,row[21],&counts).is_ok());
    assert!(validate(line,FIRST+1,4096,row[21],&counts).is_err());
    assert!(validate(line,FIRST,4096,"other",&counts).is_err());
    assert!(validate(&line.replacen("\t4096\t0\t","\t4095\t1\t",1),FIRST,4096,row[21],&counts).is_err());
    for i in 0..counts.len() {
        let mut changed = counts;
        changed[i]+=1;
        assert!(validate(line,FIRST,4096,row[21],&changed).is_err());
    }
}

#[test]
fn named_causes_are_separate_from_registration_and_repeated_events_count_once_per_game() {
    let id = Format::gen9_ou().dex.item_by_name("Leftovers").unwrap();
    let mut table = Inventory::default();
    table.add(Entry::Item(id),"registered",5,0);
    let target = pikapro::event::Actor {pos:pikapro::Position::new(SideId::P1,0),active:true,id:0,
        species:Format::gen9_ou().dex.species_by_name("Vaporeon").unwrap()};
    let event = BattleEvent::Heal {target,hp:70,max_hp:160,status:pikapro::Status::None,
        source:HealSource::Effect(Cause::item(id))};
    assert_eq!(table.0.len(),1);
    for (seed,turn) in [(5,2),(5,3),(6,1)] { table.event(&event,seed,turn); }
    let row = &table.0[&(Entry::Item(id),"healing")];
    assert_eq!((row.occurrences,row.games,row.first,row.turn),(3,2,5,2));
}

#[test]
fn the_tracker_keeps_protection_distinct_from_damage() {
    let m = Format::gen9_ou().dex.move_by_name("Tackle").unwrap();
    let mut table = Inventory::default();
    let mut turn = TurnRecord::default();
    turn.action=TurnAction::Move;
    turn.move_id=Some(m);
    turn.outcome=MoveOutcome::Protected;
    table.result(&turn,22,1);
    let tag = |event| (Entry::Move(m),event);
    assert_eq!(table.0[&tag("protected")].turn,1);
    assert!(!table.0.contains_key(&tag("damage")));
    turn.outcome=MoveOutcome::Hit;
    turn.dealt[0]=5;
    turn.crit=true;
    table.result(&turn,22,2);
    assert_eq!(table.0[&tag("damage")].turn,2);
    assert_eq!(table.0[&tag("critical")].occurrences,1);
}

#[test]
fn a_verified_game_produces_inventory_rows_and_terminal_move_outcomes() {
    let game = super::imprison().unwrap();
    let mut inventory = Inventory::default();
    inventory.visit(&game,669386385).unwrap();
    let mut bytes = Vec::new();
    inventory.write(&mut bytes).unwrap();
    assert!(String::from_utf8(bytes).unwrap().contains("\tStruggle\tannounced\t"));
    let n = inventory.0.iter().filter_map(|(&(entry,event),c)|
        (matches!(entry,Entry::Species(_)) && event=="registered").then_some(c.occurrences)).sum::<u64>();
    assert_eq!(n,12);
    let outcomes = inventory.0.iter().filter_map(|(&(entry,event),c)| {
        (matches!(entry,Entry::Move(_)) && matches!(event,"protected"|"failed"|"immune"|"missed"|
            "damage"|"no_recorded_damage"|"unclassified")).then_some(c.occurrences)
    }).sum::<u64>();
    let announced = game.replay.battle.events().iter().filter(|e| matches!(e,BattleEvent::Move {..})).count();
    assert_eq!(outcomes,announced as u64);
}
