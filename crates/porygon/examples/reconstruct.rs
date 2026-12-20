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

#[path = "arena/strata.rs"]
mod strata;
use strata::canonical as normalize;

#[derive(Default)]
struct Calibration {
    seen: usize,
    support: usize,
    inclusion: f64,
    systematic: f64,
    brier: f64,
    ess: f64,
}

impl Calibration {
    fn score(&mut self, truth: &pikapro::PokemonSet, prior: &[pikapro::PokemonSet]) {
        self.seen += 1;
        if prior.is_empty() { return; }
        let n = prior.len() as f64;
        let mass = prior.iter().filter(|s| *s == truth).count() as f64 / n;
        self.support += usize::from(mass > 0.);
        self.inclusion += 1. - (1. - mass).powi(3);
        self.systematic += (3.*mass).min(1.);
        let mut concentration = 0.;
        let mut tera = 0.;
        for s in prior {
            concentration += prior.iter().filter(|t| *t == s).count() as f64 / (n*n);
            tera += prior.iter().filter(|t| t.tera_type == s.tera_type).count() as f64 / (n*n);
            if s.tera_type == truth.tera_type { tera -= 2./n; }
        }
        self.ess += 1./concentration;
        self.brier += 1. + tera;
    }
}

fn main() -> Result<(), String> {
    use pikapro::BattleRng;
    use porygon::contract::{Stream, stream_seed};
    let source = porygon::Teams::gen9ou_sets()?;
    let mut prior = std::collections::HashMap::<_,Vec<_>>::new();
    for seed in 72000..76096 {
        for set in source.generate(seed)?.sets {
            prior.entry(set.species).or_default().push(normalize(set));
        }
    }
    for sets in prior.values_mut() { strata::group(sets); }
    let mut rng = BattleRng::new(Seed::fast(82));
    let mut stats = Calibration::default();
    let mut accepted = 0;
    let mut all_supported = 0;
    for seed in 163_840_000..163_840_512 {
        let own = source.generate(stream_seed(seed, Stream::Teams))?;
        let truth = source.generate(stream_seed(seed ^ porygon::teams::OPPONENT_MASK, Stream::Teams))?;
        let mut observed = Battle::new(Format::gen9_ou(), [own.clone(), truth.clone()],
            BattleOptions::new(Seed::fast(stream_seed(seed, Stream::Battle)))).map_err(|e| format!("{e:?}"))?;
        let mut public = PublicTracker::for_format(observed.format());
        for event in observed.drain_events() { public.apply(&event); }
        let overlay = OwnOverlay::from_request(&observed.request_data(SideId::P1));
        let view = PlayerView::new(SideId::P1, &public, &overlay);
        let candidate: Option<Vec<_>> = view.foe_side().mons.iter().map(|m| {
            let pool = prior.get(&m.details_species)?;
            let offset = rng.random((3 * pool.len()) as u32) as usize;
            let mut set = pool[strata::index(pool.len(), offset, 0)].clone();
            set.gender = Some(m.gender);
            Some(set)
        }).collect();
        if let Some(sets) = candidate
            && reconstruct(&view, own, Team::new(sets), Seed::fast(u64::from(rng.next_u32()))).is_ok() {
            accepted += 1;
        }
        let before = stats.support;
        for set in truth.sets {
            let options = prior.get(&set.species).ok_or("missing species in preview prior")?;
            stats.score(&normalize(set), options);
        }
        all_supported += usize::from(stats.support == before + 6);
    }
    let n = stats.seen as f64;
    println!("previews=512 accepted={accepted} all_supported={all_supported} sets={} supported={} inclusion3={:.5} systematic3={:.5} tera_brier={:.5} effective_sets={:.5}",
        stats.seen, stats.support, stats.inclusion/n, stats.systematic/n, stats.brier/n, stats.ess/n);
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
