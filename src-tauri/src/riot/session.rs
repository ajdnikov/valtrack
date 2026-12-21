//! A connected session: local client + authenticated remote client, with token refresh.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::content::Content;
use super::error::{Result, RiotError};
use super::live::Clients;
use super::local::LocalClient;
use super::lockfile::Lockfile;
use super::region::Region;
use super::remote::{RemoteClient, detect_client_version};

/// Riot access tokens last about an hour; refresh well before that.
const TOKEN_MAX_AGE: Duration = Duration::from_secs(30 * 60);

pub struct Session {
    pub lockfile: Lockfile,
    pub local: LocalClient,
    pub remote: RemoteClient,
    /// Own Riot ID (game name, tag line), looked up once at connect.
    pub riot_id: Option<(String, String)>,
    pub content: Arc<Content>,
    /// Bumped whenever tokens are refreshed, so holders of `Clients` know to update.
    pub generation: u64,
    tokens_fetched: Instant,
}

impl Session {
    /// Connects to a running Riot Client with Valorant open.
    pub async fn connect(lockfile: Lockfile) -> Result<Self> {
        let local = LocalClient::new(&lockfile)?;
        // 404 here means nobody is signed in to the Riot Client yet.
        let tokens = local.entitlements().await.map_err(|e| {
            if e.is_not_found() { RiotError::ValorantNotRunning } else { e }
        })?;
        // Region comes from the running game; remembered so the app also works with it closed.
        let region = match local.valorant_region().await {
            Ok(r) => {
                Region::remember(&r, &tokens.subject);
                r
            }
            Err(RiotError::ValorantNotRunning) => {
                Region::remembered(&tokens.subject).ok_or(RiotError::ValorantNotRunning)?
            }
            Err(e) => return Err(e),
        };
        let http = reqwest::Client::builder().build()?;
        let version = detect_client_version(&http).await?;
        let remote = RemoteClient::new(http, region, version, tokens);
        let riot_id = remote
            .names(&[remote.puuid().to_string()])
            .await
            .ok()
            .and_then(|v| v.into_iter().next())
            .map(|n| (n.game_name, n.tag_line));
        let content = remote.content().await.map(|v| Content::parse(&v)).unwrap_or_default();
        Ok(Self {
            lockfile,
            local,
            remote,
            riot_id,
            content: Arc::new(content),
            generation: 0,
            tokens_fetched: Instant::now(),
        })
    }

    pub fn puuid(&self) -> &str {
        self.remote.puuid()
    }

    pub async fn ensure_fresh_tokens(&mut self) -> Result<()> {
        if self.tokens_fetched.elapsed() >= TOKEN_MAX_AGE {
            let tokens = self.local.entitlements().await?;
            self.remote.set_tokens(tokens);
            self.tokens_fetched = Instant::now();
            self.generation += 1;
        }
        Ok(())
    }

    pub fn clients(&self) -> Clients {
        Clients { local: self.local.clone(), remote: self.remote.clone(), content: self.content.clone() }
    }
}
