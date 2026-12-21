use std::path::PathBuf;

use super::error::{Result, RiotError};

/// Contents of the Riot Client lockfile: `name:pid:port:password:protocol`.
#[derive(Clone, PartialEq, Eq)]
pub struct Lockfile {
    pub name: String,
    pub pid: u32,
    pub port: u16,
    pub password: String,
    pub protocol: String,
}

impl std::fmt::Debug for Lockfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lockfile")
            .field("name", &self.name)
            .field("pid", &self.pid)
            .field("port", &self.port)
            .field("password", &"<hidden>")
            .field("protocol", &self.protocol)
            .finish()
    }
}

impl Lockfile {
    pub fn default_path() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join(r"Riot Games\Riot Client\Config\lockfile"))
    }

    pub fn parse(s: &str) -> Result<Self> {
        let parts: Vec<&str> = s.trim().split(':').collect();
        if parts.len() != 5 {
            return Err(RiotError::BadLockfile);
        }
        Ok(Self {
            name: parts[0].to_string(),
            pid: parts[1].parse().map_err(|_| RiotError::BadLockfile)?,
            port: parts[2].parse().map_err(|_| RiotError::BadLockfile)?,
            password: parts[3].to_string(),
            protocol: parts[4].to_string(),
        })
    }

    /// Reads the lockfile; `ClientNotRunning` if it does not exist.
    pub async fn read() -> Result<Self> {
        let path = Self::default_path().ok_or(RiotError::ClientNotRunning)?;
        match tokio::fs::read_to_string(&path).await {
            Ok(s) => Self::parse(&s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(RiotError::ClientNotRunning),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lockfile() {
        let lf = Lockfile::parse("Riot Client:1234:56789:abcDEF-123:https\n").unwrap();
        assert_eq!(lf.pid, 1234);
        assert_eq!(lf.port, 56789);
        assert_eq!(lf.password, "abcDEF-123");
        assert_eq!(lf.protocol, "https");
    }

    #[test]
    fn rejects_garbage() {
        assert!(Lockfile::parse("nope").is_err());
    }
}
