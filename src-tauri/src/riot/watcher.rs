//! Polls the Riot Client and publishes the current game status.

use std::time::Duration;

use serde::Serialize;
use tokio::sync::watch;

use super::error::RiotError;
use super::live::Clients;
use super::lockfile::Lockfile;
use super::presence::{self, LoopState};
use super::region::Region;
use super::session::Session;

pub const POLL_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub enum Phase {
    /// Riot Client is not running.
    #[default]
    ClientClosed,
    /// Riot Client is running but Valorant is not.
    ClientOnly,
    Menus,
    Pregame,
    InGame,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Me {
    pub puuid: String,
    pub game_name: String,
    pub tag_line: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct Status {
    pub phase: Phase,
    pub me: Option<Me>,
    pub region: Option<Region>,
    pub client_version: Option<String>,
    pub match_id: Option<String>,
    pub map: Option<String>,
    pub queue_id: Option<String>,
    pub party_id: Option<String>,
    pub score_ally: Option<i64>,
    pub score_enemy: Option<i64>,
    pub error: Option<String>,
}

impl Status {
    fn phase(phase: Phase) -> Self {
        Self { phase, ..Default::default() }
    }
    fn error(e: &RiotError) -> Self {
        Self { phase: Phase::Unknown, error: Some(e.to_string()), ..Default::default() }
    }
}

#[derive(Default)]
pub struct Watcher {
    session: Option<Session>,
    /// Phase the cached match ID belongs to.
    match_phase: Option<Phase>,
    match_id: Option<String>,
    /// Receives the connected clients (or None when disconnected).
    clients_tx: Option<watch::Sender<Option<Clients>>>,
    /// Session generation last sent on `clients_tx`.
    sent_generation: Option<u64>,
    /// Set when the session was dropped, so the next publish always sends.
    clients_dirty: bool,
}

impl Watcher {
    pub fn with_clients(mut self, tx: watch::Sender<Option<Clients>>) -> Self {
        self.clients_tx = Some(tx);
        self
    }

    /// Runs forever, publishing every status change.
    pub async fn run(mut self, tx: watch::Sender<Status>) {
        loop {
            let status = self.tick().await;
            self.publish_clients();
            tx.send_if_modified(|cur| {
                if *cur != status {
                    *cur = status;
                    true
                } else {
                    false
                }
            });
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    }

    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    pub async fn tick(&mut self) -> Status {
        let lockfile = match Lockfile::read().await {
            Ok(lf) => lf,
            Err(RiotError::ClientNotRunning) => {
                self.reset();
                return Status::phase(Phase::ClientClosed);
            }
            Err(e) => return Status::error(&e),
        };

        // (Re)connect when the Riot Client restarted (new port/password).
        if self.session.as_ref().is_none_or(|s| s.lockfile != lockfile) {
            self.reset();
            match Session::connect(lockfile).await {
                Ok(s) => self.session = Some(s),
                Err(RiotError::ValorantNotRunning) => return Status::phase(Phase::ClientOnly),
                Err(e) => return Status::error(&e),
            }
        }
        let session = self.session.as_mut().expect("session set above");

        if let Err(e) = session.ensure_fresh_tokens().await {
            self.reset();
            return Status::error(&e);
        }

        let presences = match session.local.presences().await {
            Ok(p) => p,
            Err(e) => {
                self.reset();
                return Status::error(&e);
            }
        };
        let puuid = session.puuid().to_string();
        let Some(me) = presences.iter().filter_map(presence::decode).find(|p| p.puuid == puuid) else {
            // Valorant is closed but you're signed in: keep the session (with the remembered
            // region) so saving and profiles still work.
            self.match_phase = None;
            self.match_id = None;
            return Status {
                me: session.riot_id.clone().map(|(n, t)| Me { puuid, game_name: n, tag_line: t }),
                region: Some(session.remote.region.clone()),
                client_version: Some(session.remote.client_version.clone()),
                ..Status::phase(Phase::ClientOnly)
            };
        };

        let phase = match me.loop_state {
            LoopState::Menus => Phase::Menus,
            LoopState::Pregame => Phase::Pregame,
            LoopState::InGame => Phase::InGame,
            LoopState::Unknown => Phase::Unknown,
        };

        // Look up the match ID once per phase; retry next tick if it is not ready yet.
        if self.match_phase != Some(phase) {
            let remote = &session.remote;
            let lookup = match phase {
                Phase::Pregame => remote.pregame_match_id(&puuid).await,
                Phase::InGame => remote.coregame_match_id(&puuid).await,
                _ => Ok(None),
            };
            match lookup {
                Ok(id) => {
                    let done = id.is_some() || !matches!(phase, Phase::Pregame | Phase::InGame);
                    self.match_id = id;
                    if done {
                        self.match_phase = Some(phase);
                    }
                }
                Err(e) => return Status { error: Some(e.to_string()), ..Status::phase(phase) },
            }
        }

        let session = self.session.as_ref().expect("session still set");
        Status {
            phase,
            me: Some(match (&session.riot_id, me.game_name.is_empty()) {
                (Some((name, tag)), true) => Me { puuid, game_name: name.clone(), tag_line: tag.clone() },
                _ => Me { puuid, game_name: me.game_name, tag_line: me.game_tag },
            }),
            region: Some(session.remote.region.clone()),
            client_version: Some(session.remote.client_version.clone()),
            match_id: self.match_id.clone(),
            map: me.map,
            queue_id: me.queue_id,
            party_id: me.party_id,
            score_ally: me.score_ally,
            score_enemy: me.score_enemy,
            error: None,
        }
    }

    fn publish_clients(&mut self) {
        let Some(tx) = &self.clients_tx else { return };
        let generation = self.session.as_ref().map(|s| s.generation);
        if !self.clients_dirty && generation == self.sent_generation {
            return;
        }
        self.clients_dirty = false;
        self.sent_generation = generation;
        tx.send_replace(self.session.as_ref().map(|s| s.clients()));
    }

    fn reset(&mut self) {
        if self.session.is_some() {
            self.clients_dirty = true;
        }
        self.session = None;
        self.match_phase = None;
        self.match_id = None;
    }
}

/// Starts the watcher on the current Tokio runtime; returns status and client receivers.
pub fn spawn() -> (watch::Receiver<Status>, watch::Receiver<Option<Clients>>) {
    let (tx, rx) = watch::channel(Status::default());
    let (ctx, crx) = watch::channel(None);
    tokio::spawn(Watcher::default().with_clients(ctx).run(tx));
    (rx, crx)
}
