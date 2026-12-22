use super::{BattleEvent,Decision,Format,Game,OwnOverlay,Result,SideId};
use pikapro::data::{AbilityId,SpeciesId};
use std::fmt::Write;

pub(super) const HEADER: &str = "seed\tseat\trequest\tprior\tspecies\tdisplayed\tability\tscarf\tfirst_move\n";

pub(super) struct Actor {
    side: SideId,
    request: u32,
    species: SpeciesId,
    ability: AbilityId,
    scarf: bool,
}

impl Actor {
    pub(super) fn snapshot(own: &OwnOverlay, side: SideId, request: u32, format: &Format) -> Result<Self> {
        let mut active=own.mons.iter().filter(|m|m.active);
        let mon=active.next().ok_or("missing active at move request")?;
        if active.next().is_some() { return Err("expected a singles request".into()); }
        Ok(Self { side, request, species:mon.species, ability:mon.ability,
            scarf:mon.item.is_some_and(|id|format.dex.item(id).name=="Choice Scarf") })
    }
}

fn id(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).map(|c|c.to_ascii_lowercase()).collect()
}

fn interval(ends: &[usize], from: u32, until: u32) -> Result<std::ops::Range<usize>> {
    if from==0 || from>=until { return Err("invalid request interval".into()); }
    let start=*ends.get(from as usize-1).ok_or("missing start of request")?;
    let end=*ends.get(until as usize-1).ok_or("missing end of request")?;
    if end<start { return Err("nonmonotone request offsets".into()); }
    Ok(start..end)
}

pub(super) fn add(output: &mut String, game: &Game, seed: u64, challenger: SideId,
                  tape: &[Decision]) -> Result<()> {
    let seat=challenger.foe();
    let dex=game.scenario.format.dex;
    let mut previous=None;
    for d in tape.iter().filter(|d|d.side==seat) {
        let request=d.request;
        let Some(prior)=previous.replace(request) else { continue; };
        let span=interval(&game.replay.chunk_ends,prior,request)?;
        let events=game.replay.battle.events().get(span).ok_or("missing order events")?;
        let Some(first)=events.iter().find(|e|matches!(e,BattleEvent::Move {..} |
            BattleEvent::Switch {..} | BattleEvent::Drag {..})) else { continue; };
        let BattleEvent::Move {user,move_id,..}=first else { continue; };
        if user.pos.side!=challenger { continue; }
        let mut pending=game.triggers.order.iter().filter(|m|m.request==prior);
        let (Some(a),Some(b))=(pending.next(),pending.next()) else { continue; };
        if a.side==b.side || pending.next().is_some() { return Err("duplicate move request".into()); }
        let actor=if a.side==challenger { a } else { b };
        writeln!(output,"{seed}\t{seat:?}\t{request}\t{prior}\t{}\t{}\t{}\t{}\t{}",
            id(dex.species(actor.species).name),id(dex.species(user.species).name),
            id(dex.ability(actor.ability).name),u8::from(actor.scarf),id(dex.move_(*move_id).name))
            .map_err(|e|e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_channel_interval_includes_opponent_only_requests_and_excludes_later_turns() {
        let ends=[2,5,8,21,35];
        assert_eq!(interval(&ends,2,4).unwrap(),5..21);
        for (from,to) in [(0,1),(2,2),(3,2),(3,6)] { assert!(interval(&ends,from,to).is_err()); }
        assert!(interval(&[8,4],1,2).is_err());
        assert_eq!(id("U-turn"),"uturn");
        assert_eq!(id("Zoroark-Hisui"),"zoroarkhisui");
    }

    #[test]
    fn snapshot_uses_the_item_on_the_active_at_the_request() {
        let game=super::super::imprison().unwrap();
        let active=&game.triggers.order;
        assert!(!active.is_empty());
        assert!(active.iter().any(|a|a.side==SideId::P1));
        assert!(active.iter().any(|a|a.side==SideId::P2));
        let format=&game.scenario.format;
        let mut own=OwnOverlay::from_battle(&game.replay.battle,SideId::P1);
        let scarf=format.dex.item_by_name("Choice Scarf").unwrap();
        for m in own.mons.iter_mut() { m.active=false; m.item=None; }
        let snapshot=|own:&OwnOverlay|Actor::snapshot(own,SideId::P1,2,format);
        assert!(snapshot(&own).is_err());
        own.mons[1].active=true;
        own.mons[0].item=Some(scarf);
        assert!(!snapshot(&own).unwrap().scarf);
        own.mons[1].item=Some(scarf);
        let captured=snapshot(&own).unwrap();
        own.mons[1].item=None;
        assert!(captured.scarf);
        assert!(!snapshot(&own).unwrap().scarf);
        own.mons[0].active=true;
        assert!(snapshot(&own).is_err());
    }
}
