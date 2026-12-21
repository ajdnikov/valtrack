//! Valorant / Riot Client integration.
//!
//! Uses the local Riot Client API (via the lockfile) for tokens and presence, and Riot's
//! game servers (glz/pd) for match and rank data. These endpoints are unofficial and may
//! change with game patches.

pub mod content;
pub mod error;
pub mod live;
pub mod local;
pub mod lockfile;
pub mod mmr;
pub mod presence;
pub mod profile;
pub mod ranks;
pub mod region;
pub mod remote;
pub mod session;
pub mod stats;
pub mod watcher;

pub use error::{Result, RiotError};
pub use live::{Clients, LiveMatch, LiveTracker};
pub use session::Session;
pub use watcher::{Phase, Status, Watcher};
