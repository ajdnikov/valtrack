use serde::{Deserialize, Serialize};

use super::error::{Result, RiotError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Region {
    /// e.g. "eu", "na", "ap", "kr", "latam", "br"
    pub region: String,
    /// e.g. "eu", "na", "ap", "kr", "pbe"
    pub shard: String,
}

impl Region {
    pub fn new(region: &str, shard: Option<&str>) -> Self {
        let region = region.to_lowercase();
        let shard = shard.map(str::to_lowercase).unwrap_or_else(|| match region.as_str() {
            "latam" | "br" => "na".to_string(),
            other => other.to_string(),
        });
        Self { region, shard }
    }

    /// Parses `-ares-deployment=eu` and `-config-endpoint=https://shared.eu.a.pvp.net`.
    pub fn from_launch_args(args: &[&str]) -> Result<Self> {
        let arg = |prefix: &str| args.iter().find_map(|a| a.strip_prefix(prefix));
        let region = arg("-ares-deployment=").ok_or_else(|| RiotError::Region("no -ares-deployment".into()))?;
        let shard = arg("-config-endpoint=").and_then(|url| {
            let host = url.split("://").nth(1)?.split('/').next()?;
            let mut parts = host.split('.');
            (parts.next()? == "shared").then(|| parts.next()).flatten()
        });
        Ok(Self::new(region, shard))
    }

    fn cache_path() -> Option<std::path::PathBuf> {
        std::env::var_os("APPDATA").map(|p| std::path::PathBuf::from(p).join(r"ValorantTracker\regions.json"))
    }

    /// Remembers an account's region, so the app can reach Riot with the game closed.
    pub fn remember(&self, puuid: &str) {
        let Some(path) = Self::cache_path() else { return };
        let mut all: std::collections::HashMap<String, Region> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if all.get(puuid) == Some(self) {
            return;
        }
        all.insert(puuid.to_string(), self.clone());
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, serde_json::to_string_pretty(&all).unwrap_or_default());
    }

    pub fn remembered(puuid: &str) -> Option<Region> {
        let s = std::fs::read_to_string(Self::cache_path()?).ok()?;
        let all: std::collections::HashMap<String, Region> = serde_json::from_str(&s).ok()?;
        all.get(puuid).cloned()
    }

    /// Match data (pregame/core-game).
    pub fn glz_url(&self) -> String {
        format!("https://glz-{}-1.{}.a.pvp.net", self.region, self.shard)
    }

    /// Player data (MMR, match history, match details, names).
    pub fn pd_url(&self) -> String {
        format!("https://pd.{}.a.pvp.net", self.shard)
    }

    /// Content and config.
    pub fn shared_url(&self) -> String {
        format!("https://shared.{}.a.pvp.net", self.shard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_args() {
        let r = Region::from_launch_args(&[
            "-launch-product=valorant",
            "-ares-deployment=eu",
            "-config-endpoint=https://shared.eu.a.pvp.net",
        ])
        .unwrap();
        assert_eq!(r, Region::new("eu", Some("eu")));
        assert_eq!(r.glz_url(), "https://glz-eu-1.eu.a.pvp.net");
    }

    #[test]
    fn latam_maps_to_na_shard() {
        let r = Region::from_launch_args(&["-ares-deployment=latam"]).unwrap();
        assert_eq!(r.shard, "na");
        assert_eq!(r.pd_url(), "https://pd.na.a.pvp.net");
    }
}
