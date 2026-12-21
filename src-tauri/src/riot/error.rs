use thiserror::Error;

#[derive(Debug, Error)]
pub enum RiotError {
    #[error("Riot Client is not running (no lockfile found)")]
    ClientNotRunning,
    #[error("lockfile is malformed")]
    BadLockfile,
    #[error("Valorant is not running")]
    ValorantNotRunning,
    #[error("could not detect region/shard: {0}")]
    Region(String),
    #[error("could not detect client version")]
    ClientVersion,
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("HTTP {status} from {url}")]
    Status { status: u16, url: String },
    #[error("unexpected response: {0}")]
    Parse(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl RiotError {
    pub fn is_not_found(&self) -> bool {
        matches!(self, RiotError::Status { status: 404, .. })
    }
}

pub type Result<T> = std::result::Result<T, RiotError>;
