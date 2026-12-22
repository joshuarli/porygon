use super::{Format, Registration, Result, SCRIPT_LIMIT, TEAM_LIMIT, pack_team, protocol::Session};
use porygon::{Manifest, contract::Fnv1a, shard::hex};
use std::sync::LazyLock;

pub(super) const LIMIT: usize = 2*TEAM_LIMIT+SCRIPT_LIMIT+512;
const VERSION: &str = "porygon-checkpoint-1";
static BUILD: LazyLock<String> = LazyLock::new(|| {
    let mut id = Fnv1a::new();
    id.write(&Manifest::gen9ou("registered","submitted").hash());
    id.write(include_bytes!("protocol.rs"));
    hex(&id.digest())
});

fn checksum(body:&str) -> String {
    let mut id = Fnv1a::new();
    id.write(body.as_bytes());
    hex(&id.digest())
}

pub(super) fn save(teams:&[Registration;2],seed:u64,prefix:&str) -> Result<String> {
    if prefix.len()>SCRIPT_LIMIT { return Err("command prefix too long".into()); }
    let mut game = Session::start(teams,seed)?;
    game.apply(prefix)?;
    let (request,side) = game.pending().ok_or("battle already complete")?;
    let format = Format::gen9_ou();
    let [left,right] = teams.each_ref().map(|t| pack_team(&t.sheet,&format));
    let body = format!("{VERSION}\tgen9ou\t{}\t{seed}\t{request}\t{side:?}\n{left}\n{right}\n{prefix}",*BUILD);
    Ok(format!("{}\n{body}",checksum(&body)))
}

pub(super) fn restore(text:&str,remaining:usize) -> Result<Session> {
    let (digest,body) = text.split_once('\n').ok_or("missing snapshot checksum")?;
    if digest!=checksum(body) { return Err("snapshot checksum mismatch".into()); }
    let mut parts = body.splitn(4,'\n');
    let mut take = || parts.next().ok_or("incomplete snapshot");
    let fields = take()?.split('\t').collect::<Vec<_>>();
    let [VERSION,"gen9ou",build,seed,request,seat] = fields.as_slice() else {
        return Err("unsupported snapshot".into());
    };
    if *build!=*BUILD { return Err("incompatible snapshot build".into()); }
    let seed = seed.parse::<u64>().map_err(|_| "invalid snapshot seed")?;
    let format = Format::gen9_ou();
    let load = |line:&str| {
        if line.len()>TEAM_LIMIT { return Err("snapshot team too long".into()); }
        Registration::packed(line,&format)
    };
    let teams = [load(take()?)?,load(take()?)?];
    let prefix = take()?;
    if prefix.len()>SCRIPT_LIMIT || remaining>SCRIPT_LIMIT-prefix.len() {
        return Err("commands exceed script limit".into());
    }
    let mut game = Session::start(&teams,seed)?;
    game.apply(prefix)?;
    let (next,side) = game.pending().ok_or("finished snapshot")?;
    if *request!=next.to_string() || *seat!=format!("{side:?}") {
        return Err("snapshot request mismatch".into());
    }
    Ok(game)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::replay;

    const FIRST: &str = include_str!("../../tests/fixtures/packed-v1/1.team");
    const SECOND: &str = include_str!("../../tests/fixtures/packed-v1/2.team");
    const SCRIPT: &str = include_str!("../../tests/fixtures/packed-v1/commands");
    const LOG: &str = include_str!("../../tests/fixtures/packed-v1/spectator");

    fn teams() -> [Registration;2] {
        [FIRST,SECOND].map(|s| Registration::packed(s,&Format::gen9_ou()).unwrap())
    }

    #[test]
    fn resume_every_submission_including_the_first_half_of_a_turn() {
        let teams = teams();
        let expected = replay(&teams,42,SCRIPT).unwrap();
        assert_eq!(expected.1,LOG);
        for (i,(k,_)) in SCRIPT.match_indices('>').enumerate() {
            let (prefix,remaining) = SCRIPT.split_at(k);
            let saved = save(&teams,42,prefix).unwrap();
            let next = &expected.0.decisions[i];
            let mut state = restore(&saved,remaining.len()).unwrap();
            assert_eq!(state.pending(),Some((next.request,next.side)));
            state.apply(remaining).unwrap();
            assert_eq!(state.finish().unwrap(),expected);
        }
        assert!(save(&teams,42,SCRIPT).is_err());
    }

    #[test]
    fn damaged_or_incompatible_snapshots_are_rejected_before_continuation() {
        let teams = teams();
        let saved = save(&teams,42,">p1 team 564213\n").unwrap();
        for bad in [saved.replacen("gen9ou","gen8ou",1),saved.replace("564213","564231"),
                    saved.replace(FIRST,SECOND),saved.trim_end().into(),format!("{saved}\n"),
                    saved.replacen("checkpoint-1","checkpoint-2",1)] {
            assert_ne!(saved,bad);
            assert!(restore(&bad,0).is_err());
        }
        let (_,body) = saved.split_once('\n').unwrap();
        for alternate in [body.replace("\tP2\n","\tP1\n"), body.replace("\t1\tP2","\t2\tP2"),
                          body.replace(&*BUILD,"other"),body.replace("gen9ou","gen9uu"),
                          body.replace("564213","565213")] {
            assert_ne!(body,alternate);
            assert!(restore(&format!("{}\n{alternate}",checksum(&alternate)),0).is_err());
        }
        assert!(restore(&saved,SCRIPT_LIMIT).is_err());
        assert!(restore(&saved,usize::MAX).is_err());
        assert!(save(&teams,42,">p2 team 123456\n").is_err());
        assert!(save(&teams,42,">p1 team 114235\n").is_err());
        let mut game = restore(&saved,20).unwrap();
        assert!(game.apply(">p1 team 123456\n").is_err());
        assert!(game.finish().is_err());
    }
}
