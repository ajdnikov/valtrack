//! Saves every match you play: right after it ends, plus a backfill of your recent history.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tokio::sync::{Notify, watch};

use crate::riot::{Clients, Phase, Status, stats};
use crate::storage::{SavedMatch, Store};

/// Matches checked on first connect (Riot keeps roughly this many in history).
const BACKFILL_MATCHES: u32 = 100;
const PAGE: u32 = 20;
/// After a match ends, check this often until it shows up (Riot takes a little while).
const AFTER_MATCH_RETRY: Duration = Duration::from_secs(20);
const AFTER_MATCH_ATTEMPTS: u32 = 45;
/// Background re-check, in case a match end was missed (e.g. the app was closed).
const PERIODIC_SYNC: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SaveStatus {
    /// Saved matches for the signed-in account.
    pub saved: usize,
    pub syncing: bool,
    /// (done, to do) while saving a batch.
    pub progress: Option<(usize, usize)>,
    /// A finished match is waiting for Riot to publish its data.
    pub waiting_for_match: bool,
    pub last_saved_at: Option<i64>,
    pub error: Option<String>,
    pub data_dir: String,
}

/// Turns Riot's match details into your row. None if you weren't a player in it.
pub fn build_row(details: &Value, me: &str, rr: &HashMap<String, (i64, i64)>) -> Option<SavedMatch> {
    let summary = stats::summarize(details);
    let line = summary.lines.get(me)?;
    let players = details.get("players").and_then(|p| p.as_array()).cloned().unwrap_or_default();
    let party_of = |p: &Value| p.get("partyId").and_then(|v| v.as_str()).map(String::from);
    let my_party = players.iter().find(|p| p.get("subject").and_then(|v| v.as_str()) == Some(me)).and_then(party_of);
    let party_size = match &my_party {
        Some(pid) => players.iter().filter(|p| party_of(p).as_ref() == Some(pid)).count().max(1),
        None => 1,
    } as i64;
    let (rr_change, tier_after) = rr.get(&summary.match_id).map_or((None, None), |(e, t)| (Some(*e), Some(*t)));
    Some(SavedMatch {
        match_id: summary.match_id.clone(),
        started_at: summary.started_at,
        map_id: summary.map_id.clone(),
        queue_id: summary.queue_id.clone(),
        agent_id: line.agent_id.clone(),
        result: if line.won {
            "win"
        } else if line.rounds_won == line.rounds_lost {
            "draw"
        } else {
            "loss"
        }
        .into(),
        rounds_won: line.rounds_won,
        rounds_lost: line.rounds_lost,
        kills: line.kills,
        deaths: line.deaths,
        assists: line.assists,
        score: line.score,
        rounds: line.rounds,
        headshots: line.headshots,
        bodyshots: line.bodyshots,
        legshots: line.legshots,
        party_size,
        rr_change,
        tier_after,
    })
}

pub struct Saver {
    store: Arc<Store>,
    clients: watch::Receiver<Option<Clients>>,
    status: watch::Receiver<Status>,
    tx: watch::Sender<SaveStatus>,
    /// Bumped after every saved match so the UI can reload the list.
    changed: watch::Sender<u64>,
    sync_now: Arc<Notify>,
}

pub struct SaverHandles {
    pub status: watch::Receiver<SaveStatus>,
    pub changed: watch::Receiver<u64>,
    pub sync_now: Arc<Notify>,
}

impl Saver {
    pub fn new(
        store: Arc<Store>,
        clients: watch::Receiver<Option<Clients>>,
        status: watch::Receiver<Status>,
    ) -> (Self, SaverHandles) {
        let (tx, status_rx) = watch::channel(SaveStatus {
            data_dir: store.dir().display().to_string(),
            ..Default::default()
        });
        let (changed, changed_rx) = watch::channel(0);
        let sync_now = Arc::new(Notify::new());
        let saver = Self { store, clients, status, tx, changed, sync_now: sync_now.clone() };
        (saver, SaverHandles { status: status_rx, changed: changed_rx, sync_now })
    }

    pub async fn run(mut self) {
        let mut owner: Option<String> = None;
        let mut last_phase = Phase::ClientClosed;
        let mut last_live_match: Option<String> = None;
        // Match that just ended, with remaining attempts.
        let mut waiting: Option<(String, u32)> = None;
        let mut next_periodic = Instant::now() + PERIODIC_SYNC;

        loop {
            let wait = if waiting.is_some() { AFTER_MATCH_RETRY } else { Duration::from_secs(60) };
            let mut forced = false;
            tokio::select! {
                _ = self.status.changed() => {}
                _ = self.clients.changed() => {}
                _ = self.sync_now.notified() => forced = true,
                _ = tokio::time::sleep(wait) => {}
            }
            let Some(c) = self.clients.borrow().clone() else { continue };
            let s = self.status.borrow().clone();
            let me = c.remote.puuid().to_string();

            // Detect the end of a live match.
            if last_phase == Phase::InGame && s.phase != Phase::InGame
                && let Some(id) = last_live_match.take()
            {
                waiting = Some((id, AFTER_MATCH_ATTEMPTS));
            }
            if s.phase == Phase::InGame && s.match_id.is_some() {
                last_live_match = s.match_id.clone();
            }
            last_phase = s.phase;

            let busy = matches!(s.phase, Phase::Pregame | Phase::InGame);
            if busy {
                // The Live tab needs Riot's rate limit during agent select and matches.
            } else if owner.as_deref() != Some(me.as_str()) {
                // New account / first connect: backfill.
                owner = Some(me.clone());
                self.refresh_count(&me);
                self.sync(&c, &me, BACKFILL_MATCHES).await;
                next_periodic = Instant::now() + PERIODIC_SYNC;
            } else if forced || Instant::now() >= next_periodic {
                self.sync(&c, &me, PAGE).await;
                next_periodic = Instant::now() + PERIODIC_SYNC;
            }

            if let Some((id, attempts)) = waiting.take() {
                if busy {
                    waiting = Some((id, attempts));
                } else if self.store.has(&me, &id).unwrap_or(false) {
                    // Saved (by this or an earlier sync).
                } else {
                    self.sync(&c, &me, PAGE).await;
                    if !self.store.has(&me, &id).unwrap_or(false) && attempts > 1 {
                        waiting = Some((id, attempts - 1));
                    }
                }
            }
            self.tx.send_if_modified(|st| {
                let w = waiting.is_some();
                let changed = st.waiting_for_match != w;
                st.waiting_for_match = w;
                changed
            });
        }
    }

    fn refresh_count(&self, me: &str) {
        let n = self.store.list(me).map(|l| l.len()).unwrap_or(0);
        self.tx.send_modify(|st| st.saved = n);
    }

    /// Saves any of your last `depth` matches that aren't stored yet.
    async fn sync(&self, c: &Clients, me: &str, depth: u32) {
        self.tx.send_modify(|st| {
            st.syncing = true;
            st.error = None;
        });
        let result = self.sync_inner(c, me, depth).await;
        self.refresh_count(me);
        self.tx.send_modify(|st| {
            st.syncing = false;
            st.progress = None;
            st.error = result.err().map(|e| e.to_string());
        });
    }

    async fn sync_inner(&self, c: &Clients, me: &str, depth: u32) -> anyhow::Result<()> {
        // Collect missing match IDs, newest first; stop paging once a page is fully saved.
        let mut missing = Vec::new();
        let mut start = 0;
        while start < depth {
            let ids = c.remote.match_history(me, start, start + PAGE, None).await?;
            if ids.is_empty() {
                break;
            }
            let new: Vec<String> = ids.into_iter().filter(|id| !self.store.has(me, id).unwrap_or(false)).collect();
            let page_done = new.is_empty();
            missing.extend(new);
            if page_done && start > 0 {
                break;
            }
            start += PAGE;
        }
        if missing.is_empty() {
            return Ok(());
        }

        // RR changes for the same range.
        let mut rr: HashMap<String, (i64, i64)> = HashMap::new();
        let mut start = 0;
        while start < depth {
            let Ok(v) = c.remote.competitive_updates(me, start, start + PAGE).await else { break };
            let list = v.get("Matches").and_then(|m| m.as_array()).cloned().unwrap_or_default();
            for m in &list {
                if let (Some(id), Some(earned)) =
                    (m.get("MatchID").and_then(|x| x.as_str()), m.get("RankedRatingEarned").and_then(|x| x.as_i64()))
                {
                    let tier = m.get("TierAfterUpdate").and_then(|x| x.as_i64()).unwrap_or(0);
                    rr.insert(id.to_string(), (earned, tier));
                }
            }
            if list.len() < PAGE as usize {
                break;
            }
            start += PAGE;
        }

        let total = missing.len();
        let mut last_err = None;
        for (i, id) in missing.iter().enumerate() {
            self.tx.send_modify(|st| st.progress = Some((i, total)));
            match c.remote.match_details(id).await {
                Ok(details) => {
                    if let Some(row) = build_row(&details, me, &rr) {
                        let row = SavedMatch { match_id: id.clone(), ..row };
                        match self.store.save(me, &details, &row) {
                            Ok(()) => {
                                self.tx.send_modify(|st| {
                                    st.saved += 1;
                                    st.last_saved_at = Some(row.started_at);
                                });
                                self.changed.send_modify(|n| *n += 1);
                            }
                            Err(e) => last_err = Some(anyhow::anyhow!("saving {id}: {e}")),
                        }
                    }
                }
                // Not published yet: the next sync picks it up.
                Err(e) if e.is_not_found() => {}
                Err(e) => last_err = Some(e.into()),
            }
        }
        match last_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}
