pub mod agent;
pub mod archive;
pub mod agents;
pub mod contract;
pub mod damage;
pub mod engine;
pub mod exchange;
pub mod kb;
pub mod policy;
pub mod search;
pub mod shard;
pub mod student;
pub mod teams;

pub use contract::{CONTRACT_VERSION, MatchId, Manifest, Outcome};
pub use engine::{Runner, play_verified};
pub use search::Search;
pub use shard::Shard;
pub use teams::Teams;

impl std::fmt::Debug for policy::Policy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Policy").field("identity", &agent::Agent::name(self)).finish_non_exhaustive()
    }
}
