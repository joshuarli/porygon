//! Independent random streams derived from one match seed.

use std::fs::File;
use std::io;
use std::io::Read;

use porygon::contract::Stream;
use porygon::contract::splitmix64;
use porygon::contract::stream_seed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchSeed(pub u64);

/// The seeds of one battle: each team, the battle's chance and the opponent's own randomness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleSeeds {
    pub battle: String,
    pub teams: [String; 2],
    pub agent: u64,
}

impl MatchSeed {
    pub fn fresh() -> io::Result<Self> {
        let mut bytes = [0; 8];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        Ok(Self(u64::from_le_bytes(bytes)))
    }

    pub fn battle_seeds(self) -> BattleSeeds {
        let teams = stream_seed(self.0, Stream::Teams);
        BattleSeeds {
            battle: showdown_seed(stream_seed(self.0, Stream::Battle)),
            teams: [showdown_seed(splitmix64(teams)), showdown_seed(splitmix64(!teams))],
            agent: stream_seed(self.0, Stream::AgentP2),
        }
    }
}

fn showdown_seed(stream: u64) -> String {
    let mut state = stream;
    let mut text = String::from("sodium,");
    for _ in 0..4 {
        state = splitmix64(state);
        text.push_str(&format!("{state:016x}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn streams_are_distinct_and_reproducible() {
        let seeds = MatchSeed(u64::MAX).battle_seeds();
        assert_eq!(seeds, MatchSeed(u64::MAX).battle_seeds());
        let mut distinct = HashSet::new();
        for match_seed in 0..200 {
            let seeds = MatchSeed(match_seed).battle_seeds();
            assert!(distinct.insert(seeds.battle));
            for team in seeds.teams {
                assert!(distinct.insert(team));
            }
        }
    }
}
