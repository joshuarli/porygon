use pikapro::{Battle, BattleOptions, Format, Request, Seed, SideId, Team};
use pikapro_view::{OwnOverlay, OwnRequest, PlayerView, PublicTracker};
use pikapro_validate::{SetInfo, check_preset};

fn reconstruct(view: &PlayerView<'_>, own: Team, candidate: Team, seed: Seed) -> Result<Battle, String> {
    if view.turn() != 0 || !matches!(view.own.request, OwnRequest::TeamPreview { bring: 6 }) {
        return Err("only initial Gen 9 OU team preview is supported".into());
    }
    let format = Format::gen9_ou();
    for team in [&own, &candidate] {
        let info = team.sets.iter().map(|s| SetInfo::new(s, "", false)).collect::<Vec<_>>();
        let checked = check_preset(&format, team, &info);
        if !checked.messages.is_empty() || checked.team != *team {
            return Err("team is illegal or requires normalization".into());
        }
    }
    let teams = if view.me == SideId::P1 { [own, candidate] } else { [candidate, own] };
    let mut battle = Battle::new(format, teams, BattleOptions::new(seed)).map_err(|e| format!("{e:?}"))?;
    if !matches!(battle.request(view.me), Request::TeamPreview { bring: 6 }) {
        return Err("unexpected request".into());
    }
    let mut tracker = PublicTracker::for_format(battle.format());
    for event in battle.drain_events() { tracker.apply(&event); }
    let overlay = OwnOverlay::from_request(&battle.request_data(view.me));
    if tracker != *view.public || overlay != *view.own {
        return Err("candidate does not match observation".into());
    }
    Ok(battle)
}

fn main() -> Result<(), String> {
    let source = porygon::Teams::gen9ou_sets()?;
    let own = source.generate(100)?;
    let candidate = source.generate(101)?;
    let mut observed = Battle::new(Format::gen9_ou(), [own.clone(), candidate.clone()], BattleOptions::new(Seed::fast(3)))
        .map_err(|e| format!("{e:?}"))?;
    let mut public = PublicTracker::for_format(observed.format());
    for event in observed.drain_events() { public.apply(&event); }
    let overlay = OwnOverlay::from_request(&observed.request_data(SideId::P1));
    let view = PlayerView::new(SideId::P1, &public, &overlay);
    reconstruct(&view, own, candidate, Seed::fast(4))?;
    println!("Synthetic team-preview reconstruction matches the player observation.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use porygon::Teams;

    #[test]
    fn preview_accepts_matching_candidate_and_rejects_other_roster() {
        let source = Teams::gen9ou_sets().unwrap();
        let own = source.generate(100).unwrap();
        let foe = source.generate(101).unwrap();
        let other = source.generate(102).unwrap();
        let mut original = Battle::new(Format::gen9_ou(), [own.clone(), foe.clone()], BattleOptions::new(Seed::fast(3))).unwrap();
        let mut public = PublicTracker::for_format(original.format());
        for event in original.drain_events() { public.apply(&event); }
        let overlay = OwnOverlay::from_request(&original.request_data(SideId::P1));
        let view = PlayerView::new(SideId::P1, &public, &overlay);
        assert!(reconstruct(&view, own.clone(), foe, Seed::fast(4)).is_ok());
        assert!(reconstruct(&view, own.clone(), other, Seed::fast(3)).is_err());
        let mut unsupported = overlay;
        unsupported.request = OwnRequest::Move;
        let unsupported_view = PlayerView::new(SideId::P1, &public, &unsupported);
        assert!(reconstruct(&unsupported_view, own.clone(), source.generate(101).unwrap(), Seed::fast(3)).is_err());
        let mut conflicting_own = own.clone();
        conflicting_own.sets.swap(0, 1);
        assert!(reconstruct(&view, conflicting_own, source.generate(101).unwrap(), Seed::fast(3)).is_err());
    }
}
