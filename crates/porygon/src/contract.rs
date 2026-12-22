// Core types for the Porygon runtime. Pure, no engine dependency beyond
// pikapro's state types where unavoidable; the CLI and engine adapters
// live in sibling modules.

use pikapro::{BattleRng, Seed};

/// Contract version. Bumped only when the wire/shard format changes in a
/// way that breaks old readers.
pub const CONTRACT_VERSION: u32 = 1;
/// Trajectory shard codec version (header + payload layout).
pub const SHARD_CODEC_VERSION: u32 = 1;
/// Donor revision this runtime is pinned to.
pub const DONOR_REV: &str = "bd86e0728a719207e564e6a3e05baf08c35d5f27";
/// Showdown oracle revision used for qualification.
pub const ORACLE_REV: &str = "7aa073fb2e466ad984fa24619312f87e42543a46";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MatchId(pub [u8; 32]);

impl std::fmt::Display for MatchId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for b in self.0 {
            write!(f, "{b:02x}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Runtime {
    Current,
    BeforeHiddenStruggle,
}

const BEFORE_HIDDEN_STRUGGLE: [u8;32] = [
    0x8a,0x67,0x8b,0xbf,0x77,0xae,0xad,0xcd,0x0e,0x0a,0xd3,0xa7,0xf4,0x2a,0x5a,0x75,
    0x8d,0x9a,0x08,0x9d,0xca,0x40,0xc2,0x67,0x84,0x4e,0xa0,0xca,0x55,0x11,0xa5,0x31,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    runtime: Runtime,
    pub contract: u32,
    pub format: String,
    pub donor: String,
    pub oracle: String,
    pub codec: u32,
    pub team_source: String,
    pub policy: String,
    pub request_cap: u32,
    pub seed_domain: u64,
}

impl Manifest {
    pub fn gen9ou(team_source: impl Into<String>, policy: impl Into<String>) -> Self {
        Self {
            runtime: Runtime::Current,
            contract: CONTRACT_VERSION,
            format: "gen9ou".into(),
            donor: DONOR_REV.into(),
            oracle: ORACLE_REV.into(),
            codec: SHARD_CODEC_VERSION,
            team_source: team_source.into(),
            policy: policy.into(),
            request_cap: 2048,
            seed_domain: 0x50_52_47_4e, // "PRGN"
        }
    }

    /// Resolve the build that produced an existing receipt. Every other
    /// field must match exactly, including the policy and generation mode.
    pub fn for_replay(mut self, expected: [u8;32]) -> Result<Self,String> {
        for runtime in [Runtime::Current, Runtime::BeforeHiddenStruggle] {
            self.runtime = runtime;
            if self.hash()==expected { return Ok(self); }
        }
        Err("unrecognized replay manifest".into())
    }

    pub(crate) fn current(&self) -> bool { self.runtime == Runtime::Current }

    /// Stable hash of the manifest, for shard identity and provenance.
    pub fn hash(&self) -> [u8; 32] {
        let mut h = Fnv1a::new();
        h.write(&self.contract.to_be_bytes());
        h.write(self.format.as_bytes());
        h.write(self.donor.as_bytes());
        h.write(self.oracle.as_bytes());
        h.write(&self.codec.to_be_bytes());
        h.write(self.team_source.as_bytes());
        h.write(self.policy.as_bytes());
        static CODE: std::sync::LazyLock<[u8; 32]> = std::sync::LazyLock::new(|| {
            let mut code = Fnv1a::new();
            for source in [
                include_str!("agents.rs"), include_str!("search.rs"), include_str!("engine.rs"),
                include_str!("agent.rs"), include_str!("damage.rs"), include_str!("teams.rs"),
                include_str!("contract.rs"), include_str!("main.rs"), include_str!("kb.rs"),
                include_str!("archive.rs"), include_str!("shard.rs"), include_str!("../../../Cargo.lock"),
            ] {
                code.write(&(source.len() as u64).to_be_bytes());
                code.write(source.as_bytes());
            }
            code.digest()
        });
        h.write(match self.runtime {
            Runtime::Current => &*CODE,
            Runtime::BeforeHiddenStruggle => &BEFORE_HIDDEN_STRUGGLE,
        });
        h.write(&self.request_cap.to_be_bytes());
        h.write(&self.seed_domain.to_be_bytes());
        h.digest()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Battle,
    AgentP1,
    AgentP2,
    Teams,
}

/// Independent RNG streams derived from one 64-bit match seed by domain
/// separation. Changing one stream never perturbs another.
pub fn stream_seed(match_seed: u64, stream: Stream) -> u64 {
    let tag: u64 = match stream {
        Stream::Battle => 0x4241_5454_4c45,
        Stream::AgentP1 => 0x5041_4750_3101,
        Stream::AgentP2 => 0x5041_4750_3201,
        Stream::Teams => 0x5455_4d53_0001,
    };
    splitmix64(match_seed ^ tag.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

pub fn rng_for(match_seed: u64, stream: Stream) -> BattleRng {
    BattleRng::new(Seed::fast(stream_seed(match_seed, stream)))
}

/// Deterministic experimental record identity.
pub fn match_id(manifest: &Manifest, match_seed: u64, swapped: bool) -> MatchId {
    record_id(manifest.hash(), match_seed, swapped)
}

pub(crate) fn record_id(manifest_hash: [u8; 32], match_seed: u64, swapped: bool) -> MatchId {
    let mut h = Fnv1a::new();
    h.write(&manifest_hash);
    h.write(&match_seed.to_be_bytes());
    h.write(&[u8::from(swapped)]);
    MatchId(h.digest())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    P1,
    P2,
    Draw,
    Aborted,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::P1 => "p1",
            Outcome::P2 => "p2",
            Outcome::Draw => "draw",
            Outcome::Aborted => "aborted",
        }
    }
}

/// One completed decision: the request number, the side, the canonical
/// choice string, and the agent's private RNG draw count is deliberately
/// omitted — the choice alone replays the battle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub request: u32,
    pub side: pikapro::SideId,
    pub choice: String,
}

/// FNV-1a, 256-bit via four independent 64-bit lanes with distinct offsets.
#[derive(Debug, Clone)]
pub struct Fnv1a {
    lanes: [u64; 4],
}

impl Fnv1a {
    const OFFSET: [u64; 4] = [
        0xcbf2_9ce4_8422_2325,
        0x8422_2325_cbf2_9ce4,
        0x9e37_79b9_7f4a_7c15,
        0xbf58_476d_1ce4_e5b9,
    ];
    const PRIME: u64 = 0x100_0000_01b3;

    pub fn new() -> Self {
        Self { lanes: Self::OFFSET }
    }

    pub fn write(&mut self, bytes: &[u8]) {
        for (i, &b) in bytes.iter().enumerate() {
            let lane = &mut self.lanes[i % 4];
            *lane ^= b as u64;
            *lane = lane.wrapping_mul(Self::PRIME);
        }
    }

    pub fn digest(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        for (i, lane) in self.lanes.iter().enumerate() {
            out[i * 8..(i + 1) * 8].copy_from_slice(&lane.to_be_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_separation() {
        assert_ne!(stream_seed(42, Stream::Battle), stream_seed(42, Stream::AgentP1));
        assert_ne!(stream_seed(42, Stream::AgentP1), stream_seed(42, Stream::AgentP2));
        assert_eq!(stream_seed(42, Stream::Battle), stream_seed(42, Stream::Battle));
    }

    #[test]
    fn match_id_stable_and_sensitive() {
        let m = Manifest::gen9ou("pikapro-teams:sets", "random");
        assert_eq!(match_id(&m, 7, false), match_id(&m, 7, false));
        assert_ne!(match_id(&m, 7, false), match_id(&m, 8, false));
        assert_ne!(match_id(&m, 7, false), match_id(&m, 7, true));
        let other = Manifest::gen9ou("pikapro-teams:uniform", "random");
        assert_ne!(m.hash(), other.hash());
    }
}
