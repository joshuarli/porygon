//! Knowledge table: replay a shard corpus and aggregate per
//! (attacking type, defending type) outcomes from the *public*
//! observation view only.
//!
//! For every recorded move decision, the battle is replayed up to
//! that decision. Before submitting, the public tracker gives the
//! foe's active types and HP fraction; after the request resolves,
//! the foe's HP fraction is read again. The delta (and whether the
//! foe fainted) is attributed to the move's type. Aggregates are
//! associations under the generating policy — not counterfactual
//! action values — and must be re-derived after any engine or
//! policy change.

use std::collections::BTreeMap;
use std::path::Path;

use pikapro::{Battle, BattleOptions, Choice, Format, Request, Seed, SideId, SlotAction};
use pikapro_view::PublicTracker;

use crate::contract::{Stream, stream_seed};
use crate::shard::Shard;
use crate::teams::Teams;

pub fn build_from_shards(dir: &Path, team_mode: &str) -> Result<Vec<(u8, u8, u32, u32, u32)>, String> {
    let source = match team_mode {
        "uniform" => Teams::gen9ou_uniform()?,
        _ => Teams::gen9ou_sets()?,
    };
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("read_dir {dir:?}: {e}"))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "shard"))
        .collect();
    paths.sort();
    let mut agg: BTreeMap<(u8, u8), (u32, u32, u32)> = BTreeMap::new();
    for path in paths {
        let shard = Shard::read(&path)?;
        aggregate_shard(&source, &shard, &mut agg)?;
    }
    Ok(agg
        .into_iter()
        .map(|((a, d), (seen, kos, dmg))| (a, d, seen, kos, dmg))
        .collect())
}

fn aggregate_shard(
    source: &Teams,
    shard: &Shard,
    agg: &mut BTreeMap<(u8, u8), (u32, u32, u32)>,
) -> Result<(), String> {
    // Teams are regenerated from the shard's seed, exactly as the
    // batch generated them. If regeneration diverges, the shard's
    // decisions would not replay, so fail rather than aggregate
    // against the wrong teams.
    let t1 = source.generate(stream_seed(shard.match_seed, Stream::Teams))?;
    let t2 = source.generate(stream_seed(shard.match_seed ^ 0x5eed, Stream::Teams))?;
    let teams = if shard.swapped { [t2, t1] } else { [t1, t2] };
    let format = Format::gen9_ou();
    let mut battle = Battle::new(
        format.clone(),
        teams,
        BattleOptions::new(Seed::fast(stream_seed(shard.match_seed, Stream::Battle))),
    )
    .map_err(|e| format!("start: {e}"))?;
    let mut tracker = PublicTracker::for_format(&format);
    let mut cursor = 0usize;
    while !battle.is_over() {
        tracker.apply_all(battle.events());
        let pending = SideId::BOTH.map(|side| battle.request(side) != Request::Wait);
        let required = pending.iter().filter(|&&p| p).count();
        if required == 0 {
            return Err("nonterminal battle without a requesting side".into());
        }
        // Attribute moves before submitting: (attacker side, attack
        // type, defend type, foe HP before).
        let mut attributed: Vec<(SideId, u8, u8, u16, u16)> = Vec::new();
        let mut submitted = 0usize;
        for side in SideId::BOTH.into_iter().filter(|s| pending[s.index()]) {
            let record = shard
                .decisions
                .get(cursor)
                .ok_or("shard decisions exhausted")?;
            let legal = *battle.legal_actions(side);
            let choice = pikapro_protocol::parse_choice_for(&battle, side, &record.choice, &[])
                .map_err(|e| format!("decode choice: {e:?}"))?;
            if !legal.is_legal(&choice) {
                return Err("shard decision is illegal on replay".into());
            }
            if let Choice::Actions(actions) = choice {
                for action in actions {
                    if let SlotAction::Move { index, .. } = action {
                        let Some((_, mon)) = tracker.side(side).active(0) else { continue };
                        let Some(move_id) = mon.moves.get(index as usize).map(|m| m.id) else { continue };
                        let Some(foe_types) = tracker.types(side.foe(), 0) else { continue };
                        let Some((_, foe)) = tracker.side(side.foe()).active(0) else { continue };
                        attributed.push((side, format.dex.move_(move_id).ty as u8, foe_types.primary as u8, foe.hp.hp, foe.hp.max));
                    }
                }
            }
            let progress = battle
                .submit(side, choice)
                .map_err(|e| format!("submit: {e:?}"))?;
            cursor += 1;
            submitted += 1;
            let expected = if submitted == required {
                pikapro::Progress::Resolved
            } else {
                pikapro::Progress::Waiting
            };
            if progress != expected {
                return Err("unexpected advancement".into());
            }
        }
        // After resolution, measure the foe's HP delta for each
        // attributed move. Singles only: the foe is the attacker's
        // opponent's slot 0. Residual damage and multi-hit moves
        // are included — this is an aggregate, not a damage
        // calculation.
        if !attributed.is_empty() {
            tracker.apply_all(battle.events());
            for (attacker, atk, def, before_hp, before_max) in attributed {
                let entry = agg.entry((atk, def)).or_default();
                entry.0 += 1;
                if before_max == 0 {
                    continue;
                }
                let Some((_, foe)) = tracker.side(attacker.foe()).active(0) else {
                    continue;
                };
                let now_hp = foe.hp.hp;
                let now_max = foe.hp.max.max(1);
                // Fraction of max HP lost, in hundredths.
                let before_frac = before_hp as u32 * 100 / before_max as u32;
                let now_frac = now_hp as u32 * 100 / now_max as u32;
                entry.2 += before_frac.saturating_sub(now_frac);
                if foe.is_fainted() {
                    entry.1 += 1;
                }
            }
        }
    }
    if cursor != shard.decisions.len() {
        return Err("shard decisions not fully consumed".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn aggregate_empty_dir_is_empty() {
        let dir = std::env::temp_dir().join("porygon-kb-empty-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rows = build_from_shards(&dir, "sets").unwrap();
        assert!(rows.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
