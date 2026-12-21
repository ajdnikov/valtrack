//! Client for Riot's game servers (glz / pd), authenticated as the signed-in player.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::sync::Semaphore;

use super::error::{Result, RiotError};
use super::local::Entitlements;
use super::region::Region;

/// Max concurrent requests to Riot's servers (shared by all clones of a client).
const MAX_CONCURRENT: usize = 4;
const MAX_RETRIES: u32 = 4;

const CLIENT_PLATFORM: &str = r#"{"platformType":"PC","platformOS":"Windows","platformOSVersion":"10.0.19042.1.256.64bit","platformChipset":"Unknown"}"#;

/// Detects the current Valorant client version string (e.g. `release-11.10-shipping-12-3456789`).
pub async fn detect_client_version(http: &reqwest::Client) -> Result<String> {
    #[derive(Deserialize)]
    struct Resp {
        data: Data,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        riot_client_version: String,
    }
    if let Ok(resp) = http.get("https://valorant-api.com/v1/version").send().await
        && let Ok(r) = resp.json::<Resp>().await
    {
        return Ok(r.data.riot_client_version);
    }
    // Fallback: the game's own log.
    let path = std::env::var_os("LOCALAPPDATA")
        .map(|p| std::path::PathBuf::from(p).join(r"VALORANT\Saved\Logs\ShooterGame.log"))
        .ok_or(RiotError::ClientVersion)?;
    let log = tokio::fs::read_to_string(path).await.map_err(|_| RiotError::ClientVersion)?;
    log.lines()
        .find_map(|l| l.split("CI server version: ").nth(1))
        .map(|v| v.trim().to_string())
        .ok_or(RiotError::ClientVersion)
}

#[derive(Clone)]
pub struct RemoteClient {
    http: reqwest::Client,
    pub region: Region,
    pub client_version: String,
    tokens: Entitlements,
    limiter: Arc<Semaphore>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlayerName {
    #[serde(rename = "Subject")]
    pub puuid: String,
    #[serde(rename = "GameName")]
    pub game_name: String,
    #[serde(rename = "TagLine")]
    pub tag_line: String,
}

impl RemoteClient {
    pub fn new(http: reqwest::Client, region: Region, client_version: String, tokens: Entitlements) -> Self {
        Self { http, region, client_version, tokens, limiter: Arc::new(Semaphore::new(MAX_CONCURRENT)) }
    }

    pub fn set_tokens(&mut self, tokens: Entitlements) {
        self.tokens = tokens;
    }

    pub fn puuid(&self) -> &str {
        &self.tokens.subject
    }

    fn request(&self, method: reqwest::Method, url: &str) -> reqwest::RequestBuilder {
        let platform = base64::engine::general_purpose::STANDARD.encode(CLIENT_PLATFORM);
        self.http
            .request(method, url)
            .bearer_auth(&self.tokens.access_token)
            .header("X-Riot-Entitlements-JWT", &self.tokens.token)
            .header("X-Riot-ClientPlatform", platform)
            .header("X-Riot-ClientVersion", &self.client_version)
            .timeout(Duration::from_secs(10))
    }

    /// Sends with a shared concurrency limit, retrying on 429 (rate limited) with backoff.
    async fn send<T: DeserializeOwned>(&self, req: reqwest::RequestBuilder, url: &str) -> Result<T> {
        // Strip the host so errors don't depend on region.
        let path = format!("/{}", url.splitn(4, '/').nth(3).unwrap_or(url));
        let _permit = self.limiter.acquire().await.expect("semaphore never closed");
        for attempt in 0..=MAX_RETRIES {
            let attempt_req = req.try_clone().ok_or_else(|| RiotError::Parse("request not cloneable".into()))?;
            let resp = attempt_req.send().await?;
            let status = resp.status();
            if status.as_u16() == 429 && attempt < MAX_RETRIES {
                let wait = resp
                    .headers()
                    .get("Retry-After")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(2u64 << attempt)
                    .min(30);
                tokio::time::sleep(Duration::from_secs(wait)).await;
                continue;
            }
            if !status.is_success() {
                return Err(RiotError::Status { status: status.as_u16(), url: path });
            }
            return Ok(resp.json().await?);
        }
        Err(RiotError::Status { status: 429, url: path })
    }

    async fn get<T: DeserializeOwned>(&self, url: String) -> Result<T> {
        self.send(self.request(reqwest::Method::GET, &url), &url).await
    }

    /// Rank/MMR data for any player.
    pub async fn mmr(&self, puuid: &str) -> Result<serde_json::Value> {
        self.get(format!("{}/mmr/v1/players/{puuid}", self.region.pd_url())).await
    }

    /// Recent ranked results with RR gained/lost per match (newest first).
    pub async fn competitive_updates(&self, puuid: &str, start: u32, end: u32) -> Result<serde_json::Value> {
        self.get(format!(
            "{}/mmr/v1/players/{puuid}/competitiveupdates?startIndex={start}&endIndex={end}&queue=competitive",
            self.region.pd_url()
        ))
        .await
    }

    /// Match ID of the agent select the player is in, if any.
    pub async fn pregame_match_id(&self, puuid: &str) -> Result<Option<String>> {
        self.match_id(format!("{}/pregame/v1/players/{puuid}", self.region.glz_url())).await
    }

    /// Match ID of the live match the player is in, if any.
    pub async fn coregame_match_id(&self, puuid: &str) -> Result<Option<String>> {
        self.match_id(format!("{}/core-game/v1/players/{puuid}", self.region.glz_url())).await
    }

    async fn match_id(&self, url: String) -> Result<Option<String>> {
        #[derive(Deserialize)]
        struct Resp {
            #[serde(rename = "MatchID")]
            match_id: String,
        }
        match self.get::<Resp>(url).await {
            Ok(r) => Ok(Some(r.match_id)),
            Err(e) if e.is_not_found() => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub async fn pregame_match(&self, match_id: &str) -> Result<serde_json::Value> {
        self.get(format!("{}/pregame/v1/matches/{match_id}", self.region.glz_url())).await
    }

    pub async fn coregame_match(&self, match_id: &str) -> Result<serde_json::Value> {
        self.get(format!("{}/core-game/v1/matches/{match_id}", self.region.glz_url())).await
    }

    /// Recent match IDs for a player (newest first), optionally filtered by queue.
    pub async fn match_history(&self, puuid: &str, start: u32, end: u32, queue: Option<&str>) -> Result<Vec<String>> {
        let queue = queue.map(|q| format!("&queue={q}")).unwrap_or_default();
        let v: serde_json::Value = self
            .get(format!(
                "{}/match-history/v1/history/{puuid}?startIndex={start}&endIndex={end}{queue}",
                self.region.pd_url()
            ))
            .await?;
        Ok(v.get("History")
            .and_then(|h| h.as_array())
            .map(|a| a.iter().filter_map(|m| m.get("MatchID")?.as_str().map(String::from)).collect())
            .unwrap_or_default())
    }

    /// Game content: acts/episodes (used for current act and peak rank).
    pub async fn content(&self) -> Result<serde_json::Value> {
        self.get(format!("{}/content-service/v3/content", self.region.shared_url())).await
    }

    /// The player's current party: (party ID, member PUUIDs).
    pub async fn party_members(&self, puuid: &str) -> Result<Option<(String, Vec<String>)>> {
        let glz = self.region.glz_url();
        let player: serde_json::Value = match self.get(format!("{glz}/parties/v1/players/{puuid}")).await {
            Ok(v) => v,
            Err(e) if e.is_not_found() => return Ok(None),
            Err(e) => return Err(e),
        };
        let Some(party_id) = player.get("CurrentPartyID").and_then(|v| v.as_str()) else {
            return Ok(None);
        };
        let party: serde_json::Value = self.get(format!("{glz}/parties/v1/parties/{party_id}")).await?;
        let members = party
            .get("Members")
            .and_then(|m| m.as_array())
            .map(|a| a.iter().filter_map(|m| m.get("Subject")?.as_str().map(String::from)).collect())
            .unwrap_or_default();
        Ok(Some((party_id.to_string(), members)))
    }

    /// Full post-match data: rounds, kills with positions, damage, economy.
    pub async fn match_details(&self, match_id: &str) -> Result<serde_json::Value> {
        self.get(format!("{}/match-details/v1/matches/{match_id}", self.region.pd_url())).await
    }

    /// Riot IDs for a list of PUUIDs. Callers must respect each player's incognito flag.
    pub async fn names(&self, puuids: &[String]) -> Result<Vec<PlayerName>> {
        let url = format!("{}/name-service/v2/players", self.region.pd_url());
        self.send(self.request(reqwest::Method::PUT, &url).json(puuids), &url).await
    }
}
