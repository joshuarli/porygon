pub mod agent;
pub mod agents;
pub mod contract;
pub mod damage;
pub mod engine;
pub mod kb;
pub mod shard;
pub mod teams;

pub use contract::{CONTRACT_VERSION, MatchId, Manifest, Outcome};
pub use engine::{Runner, play_verified};
pub use shard::Shard;
pub use teams::Teams;
