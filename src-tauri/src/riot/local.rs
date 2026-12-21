//! Client for the Riot Client's local HTTPS API (127.0.0.1:<port from lockfile>).

use std::time::Duration;

use base64::Engine;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::error::{Result, RiotError};
use super::lockfile::Lockfile;
use super::region::Region;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entitlements {
    pub access_token: String,
    /// Entitlements JWT.
    pub token: String,
    /// The signed-in player's PUUID.
    pub subject: String,
}

impl std::fmt::Debug for Entitlements {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entitlements")
            .field("subject", &self.subject)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawPresence {
    pub puuid: String,
    #[serde(default)]
    pub product: String,
    #[serde(default)]
    pub game_name: String,
    #[serde(default)]
    pub game_tag: String,
    /// Base64-encoded JSON blob with the game-specific presence.
    #[serde(default)]
    pub private: Option<String>,
}

#[derive(Deserialize)]
struct PresencesResponse {
    presences: Vec<RawPresence>,
}

#[derive(Clone)]
pub struct LocalClient {
    http: reqwest::Client,
    base: String,
    auth: String,
}

impl LocalClient {
    pub fn new(lf: &Lockfile) -> Result<Self> {
        // The local API uses a self-signed certificate, so certificate checks are off.
        // This client only ever talks to 127.0.0.1.
        let http = reqwest::Client::builder()
            .tls_danger_accept_invalid_certs(true)
            .timeout(Duration::from_secs(5))
            .build()?;
        let creds = base64::engine::general_purpose::STANDARD.encode(format!("riot:{}", lf.password));
        Ok(Self {
            http,
            base: format!("https://127.0.0.1:{}", lf.port),
            auth: format!("Basic {creds}"),
        })
    }

    async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let url = format!("{}{}", self.base, path);
        let resp = self
            .http
            .get(&url)
            .header("Authorization", &self.auth)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(RiotError::Status { status: resp.status().as_u16(), url: path.to_string() });
        }
        Ok(resp.json().await?)
    }

    pub async fn entitlements(&self) -> Result<Entitlements> {
        self.get_json("/entitlements/v1/token").await
    }

    pub async fn presences(&self) -> Result<Vec<RawPresence>> {
        Ok(self.get_json::<PresencesResponse>("/chat/v4/presences").await?.presences)
    }

    /// Reads region and shard from the running Valorant session's launch arguments.
    pub async fn valorant_region(&self) -> Result<Region> {
        let sessions: serde_json::Value = self.get_json("/product-session/v1/external-sessions").await?;
        let obj = sessions.as_object().ok_or_else(|| RiotError::Parse("external-sessions".into()))?;
        let session = obj
            .values()
            .find(|s| s.get("productId").and_then(|v| v.as_str()) == Some("valorant"))
            .ok_or(RiotError::ValorantNotRunning)?;
        let args: Vec<&str> = session
            .pointer("/launchConfiguration/arguments")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
            .unwrap_or_default();
        Region::from_launch_args(&args)
    }
}
