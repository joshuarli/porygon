//! Trusted, offline test comparator. It never launches an oracle or reads a
//! URL. The operator must supply a capture made with the exact pinned oracle.

use std::fs::File;
use std::io::Read;

use pikapro::Format;
use pikapro_conformance::{
    Scenario, check_replay_channels, compare, compare_requests, normalize, render_raw,
    scenario_json, try_replay,
};
use pikapro_protocol::import_sheet;

use super::{Action, FIXTURES, FORMAT, Fail, run, teams};

const MAX_TRACE: u64 = 16 * 1024 * 1024;

fn scenario(value: u16, actions: &[Action]) -> Fail<Scenario> {
    let format = Format::gen9_ou();
    let listed = |side: usize| {
        import_sheet(FIXTURES[side], &format)
            .map(|s| s.team)
            .map_err(|e| format!("fixture import: {e}"))
    };
    let listed = [listed(0)?, listed(1)?];
    Ok(Scenario {
        format,
        seed: [1, 2, 3, value],
        teams: teams()?,
        choices: actions.iter().map(|a| (a.side, a.choice.clone())).collect(),
        // The authored fixtures have neither nicknames nor shiny settings.
        nicknames: [Vec::new(), Vec::new()],
        shiny: [Vec::new(), Vec::new()],
        listed: Some(listed),
        team_seeds: None,
    })
}

pub(super) fn input(value: u16, actions: &[Action]) -> Fail<String> {
    Ok(scenario_json(&scenario(value, actions)?, FORMAT))
}

fn compare_trace(value: u16, ours: &super::Run, theirs: &[String]) -> Fail<()> {
    let case = scenario(value, &ours.actions)?;
    let replay = try_replay(&case, true)?;
    if replay.battle.result() != Some(ours.result) {
        return Err("donor conformance replay changed the terminal result".into());
    }
    let raw = render_raw(&case, &replay);
    if let Some(diff) = compare(&raw, theirs, false) {
        return Err(format!("mechanics divergence at compared line {}:\n{diff}", diff.index + 1));
    }
    if let Some(diff) = compare_requests(&raw, theirs) {
        return Err(format!("request divergence: {diff}"));
    }
    if let Some((side, diff)) = check_replay_channels(&case, &replay, &normalize(theirs, false), false) {
        return Err(format!("{side:?} channel divergence at compared line {}:\n{diff}", diff.index + 1));
    }
    Ok(())
}

pub(super) fn compare_file(value: u16, path: &str) -> Fail<()> {
    let meta = std::fs::metadata(path).map_err(|e| format!("capture metadata: {e}"))?;
    if !meta.is_file() || meta.len() > MAX_TRACE {
        return Err("capture must be a regular file of at most 16 MiB".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| format!("capture open: {e}"))?
        .take(MAX_TRACE + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("capture read: {e}"))?;
    if bytes.len() as u64 > MAX_TRACE {
        return Err("capture exceeded 16 MiB while reading".into());
    }
    let trace = String::from_utf8(bytes).map_err(|_| "capture must be UTF-8")?;
    let theirs: Vec<_> = trace.lines().map(str::to_owned).collect();
    let ours = run(teams()?, value, None)?;
    compare_trace(value, &ours, &theirs)?;
    println!("porygon-probe-v0 status=matched-supplied-capture provenance=caller-unverified seed={value}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_self_control_matches_and_altered_evidence_fails() {
        let value = 4;
        let run = run(teams().unwrap(), value, None).unwrap();
        let case = scenario(value, &run.actions).unwrap();
        let raw = render_raw(&case, &try_replay(&case, true).unwrap());
        compare_trace(value, &run, &raw).unwrap();

        let mut wrong_event = raw.clone();
        let line = wrong_event.iter_mut().find(|l| l.starts_with("|move|")).unwrap();
        line.push_str("|incorrect");
        assert!(compare_trace(value, &run, &wrong_event).unwrap_err().starts_with("mechanics divergence"));

        let mut missing_request = raw;
        missing_request.retain(|l| !l.starts_with("|request|"));
        assert!(compare_trace(value, &run, &missing_request).unwrap_err().starts_with("request divergence"));
    }
}
