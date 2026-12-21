//! Live match tracking: roster, names, parties, ranks and recent stats.
//!
//! When the watcher reports agent select or a live match, a loader task builds a
//! [`LiveMatch`] and publishes it repeatedly as data arrives (ranks first, then stats).
//! Players who hide their name stay hidden unless they are you or in your party.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

use super::content::Content;
use super::error::{Result, RiotError};
use super::local::LocalClient;
use super::mmr::{self, RankInfo};
use super::presence;
use super::profile::{self, Profile};
use super::remote::RemoteClient;
use super::stats::{self, MatchSummary, RecentStats};
use super::watcher::{Phase, Status};

/// How many recent competitive matches feed K/D, HS% and ACS.
pub const RECENT_MATCHES: u32 = 5;
const CACHE_TTL: Duration = Duration::from_secs(15 * 60);
const PREGAME_POLL: Duration = Duration::from_secs(2);

/// Connected clients, shared from the watcher.
#[derive(Clone)]
pub struct Clients {
    pub local: LocalClient,
    pub remote: RemoteClient,
    pub content: Arc<Content>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LiveSource {
    Pregame,
    InGame,
    /// Your last match, shown when you are not in one (for trying out the tab).
    Preview,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LivePlayer {
    pub puuid: String,
    pub team_id: String,
    pub is_me: bool,
    pub is_ally: bool,
    pub agent_id: Option<String>,
    pub agent_locked: bool,
    /// The player hides their name; `game_name` / `tag_line` are then always None.
    pub hidden: bool,
    pub game_name: Option<String>,
    pub tag_line: Option<String>,
    pub level: Option<i64>,
    /// Party number (1, 2, …) shared by players queued together; None if solo.
    pub party: Option<u8>,
    pub rank: Option<RankInfo>,
    pub rank_failed: bool,
    pub stats: Option<RecentStats>,
    pub stats_loading: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiveMatch {
    pub match_id: String,
    pub source: LiveSource,
    pub map_id: Option<String>,
    pub queue_id: Option<String>,
    pub players: Vec<LivePlayer>,
    /// The match is over or you left it; data shown is from when it was live.
    pub ended: bool,
}

// ---------------------------------------------------------------------------
// Roster parsing

#[derive(Debug, Clone)]
struct RosterEntry {
    puuid: String,
    team_id: String,
    agent_id: Option<String>,
    locked: bool,
    incognito: bool,
    hide_level: bool,
    level: Option<i64>,
    party_hint: Option<String>,
    name_hint: Option<(String, String)>,
}

#[derive(Debug, Clone)]
struct Roster {
    map_id: Option<String>,
    queue_id: Option<String>,
    entries: Vec<RosterEntry>,
}

fn str_of(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(String::from)
}

fn identity_entry(p: &Value, team_id: String, locked: bool) -> Option<RosterEntry> {
    let id = p.get("PlayerIdentity").cloned().unwrap_or(Value::Null);
    Some(RosterEntry {
        puuid: str_of(p, "Subject")?,
        team_id,
        agent_id: str_of(p, "CharacterID").map(|s| s.to_lowercase()),
        locked,
        incognito: id.get("Incognito").and_then(|v| v.as_bool()).unwrap_or(false),
        hide_level: id.get("HideAccountLevel").and_then(|v| v.as_bool()).unwrap_or(false),
        level: id.get("AccountLevel").and_then(|v| v.as_i64()),
        party_hint: None,
        name_hint: None,
    })
}

fn parse_pregame(v: &Value) -> Roster {
    let team = v.get("AllyTeam").cloned().unwrap_or(Value::Null);
    let team_id = str_of(&team, "TeamID").unwrap_or_default();
    let entries = team
        .get("Players")
        .and_then(|p| p.as_array())
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let locked = p.get("CharacterSelectionState").and_then(|s| s.as_str()) == Some("locked");
            identity_entry(p, team_id.clone(), locked)
        })
        .collect();
    Roster { map_id: str_of(v, "MapID"), queue_id: str_of(v, "QueueID"), entries }
}

fn parse_coregame(v: &Value) -> Roster {
    let entries = v
        .get("Players")
        .and_then(|p| p.as_array())
        .into_iter()
        .flatten()
        .filter_map(|p| identity_entry(p, str_of(p, "TeamID").unwrap_or_default(), true))
        .collect();
    let queue_id = v.pointer("/MatchmakingData/QueueID").and_then(|q| q.as_str()).map(String::from);
    Roster { map_id: str_of(v, "MapID"), queue_id, entries }
}

/// Roster from finished match details (used for the preview). Match details carry no
/// incognito flag, so everyone outside your party is treated as hidden.
fn parse_details(v: &Value) -> Roster {
    let info = v.get("matchInfo").cloned().unwrap_or(Value::Null);
    let entries = v
        .get("players")
        .and_then(|p| p.as_array())
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some(RosterEntry {
                puuid: str_of(p, "subject")?,
                team_id: str_of(p, "teamId").unwrap_or_default(),
                agent_id: str_of(p, "characterId").map(|s| s.to_lowercase()),
                locked: true,
                incognito: true,
                hide_level: false,
                level: p.get("accountLevel").and_then(|l| l.as_i64()),
                party_hint: str_of(p, "partyId"),
                name_hint: str_of(p, "gameName").zip(str_of(p, "tagLine")),
            })
        })
        .collect();
    Roster { map_id: str_of(&info, "mapId"), queue_id: str_of(&info, "queueID"), entries }
}

// ---------------------------------------------------------------------------
// Caches

#[derive(Default)]
pub struct Caches {
    ranks: Mutex<HashMap<String, (Instant, RankInfo)>>,
    stats: Mutex<HashMap<String, (Instant, RecentStats)>>,
    matches: Mutex<HashMap<String, Arc<MatchSummary>>>,
}

fn cached<T: Clone>(map: &Mutex<HashMap<String, (Instant, T)>>, key: &str) -> Option<T> {
    let map = map.lock().unwrap();
    map.get(key).filter(|(at, _)| at.elapsed() < CACHE_TTL).map(|(_, v)| v.clone())
}

pub(crate) async fn rank(c: &Clients, caches: &Caches, puuid: &str) -> Result<RankInfo> {
    if let Some(r) = cached(&caches.ranks, puuid) {
        return Ok(r);
    }
    let r = mmr::parse(&c.remote.mmr(puuid).await?, &c.content);
    caches.ranks.lock().unwrap().insert(puuid.to_string(), (Instant::now(), r.clone()));
    Ok(r)
}

/// Summary of a finished match (fetched once, then cached for the session).
pub(crate) async fn match_summary(c: &Clients, caches: &Caches, match_id: &str) -> Result<Arc<MatchSummary>> {
    if let Some(m) = caches.matches.lock().unwrap().get(match_id) {
        return Ok(m.clone());
    }
    let mut summary = stats::summarize(&c.remote.match_details(match_id).await?);
    if summary.match_id.is_empty() {
        summary.match_id = match_id.to_string();
    }
    let summary = Arc::new(summary);
    caches.matches.lock().unwrap().insert(match_id.to_string(), summary.clone());
    Ok(summary)
}

async fn recent_stats(c: &Clients, caches: &Caches, puuid: &str) -> Result<Option<RecentStats>> {
    if let Some(s) = cached(&caches.stats, puuid) {
        return Ok(Some(s));
    }
    let ids = c.remote.match_history(puuid, 0, RECENT_MATCHES, Some("competitive")).await?;
    let mut lines = Vec::new();
    for id in &ids {
        if let Some(line) = match_summary(c, caches, id).await?.lines.get(puuid) {
            lines.push(line.clone());
        }
    }
    if lines.is_empty() {
        return Ok(None);
    }
    let s = stats::aggregate(&lines);
    caches.stats.lock().unwrap().insert(puuid.to_string(), (Instant::now(), s.clone()));
    Ok(Some(s))
}

// ---------------------------------------------------------------------------
// Loading

/// The match being built, published on every change.
struct Shared {
    m: Mutex<LiveMatch>,
    tx: Arc<watch::Sender<Option<LiveMatch>>>,
}

impl Shared {
    fn publish(&self) {
        let snap = self.m.lock().unwrap().clone();
        self.tx.send_replace(Some(snap));
    }

    fn update(&self, puuid: &str, f: impl FnOnce(&mut LivePlayer)) {
        {
            let mut m = self.m.lock().unwrap();
            if let Some(p) = m.players.iter_mut().find(|p| p.puuid == puuid) {
                f(p);
            }
        }
        self.publish();
    }

    /// Agent select: pick up newly hovered/locked agents.
    fn update_agents(&self, roster: &Roster) {
        let changed = {
            let mut m = self.m.lock().unwrap();
            let mut changed = false;
            for e in &roster.entries {
                if let Some(p) = m.players.iter_mut().find(|p| p.puuid == e.puuid)
                    && (p.agent_id != e.agent_id || p.agent_locked != e.locked)
                {
                    p.agent_id = e.agent_id.clone();
                    p.agent_locked = e.locked;
                    changed = true;
                }
            }
            changed
        };
        if changed {
            self.publish();
        }
    }
}

/// PUUID → party ID, from presences plus your own party.
async fn party_map(c: &Clients, me: &str, roster: &Roster) -> HashMap<String, String> {
    let mut map: HashMap<String, String> = roster
        .entries
        .iter()
        .filter_map(|e| Some((e.puuid.clone(), e.party_hint.clone()?)))
        .collect();
    if !map.is_empty() {
        return map;
    }
    if let Ok(presences) = c.local.presences().await {
        for p in presences.iter().filter_map(presence::decode) {
            if let Some(party) = p.party_id {
                map.insert(p.puuid, party);
            }
        }
    }
    if let Ok(Some((party, members))) = c.remote.party_members(me).await {
        for m in members {
            map.insert(m, party.clone());
        }
    }
    map
}

async fn build(c: &Clients, match_id: String, source: LiveSource, roster: &Roster) -> LiveMatch {
    let me = c.remote.puuid().to_string();
    let parties = party_map(c, &me, roster).await;
    let my_party = parties.get(&me).cloned();
    let my_team = roster.entries.iter().find(|e| e.puuid == me).map(|e| e.team_id.clone());

    // Number parties with 2+ members in this match, in roster order.
    let mut party_numbers: HashMap<String, u8> = HashMap::new();
    for e in &roster.entries {
        let Some(pid) = parties.get(&e.puuid) else { continue };
        let size = roster.entries.iter().filter(|o| parties.get(&o.puuid) == Some(pid)).count();
        if size >= 2 && !party_numbers.contains_key(pid) {
            let n = party_numbers.len() as u8 + 1;
            party_numbers.insert(pid.clone(), n);
        }
    }

    let hidden = |e: &RosterEntry| {
        e.incognito && e.puuid != me && (my_party.is_none() || parties.get(&e.puuid) != my_party.as_ref())
    };

    // Names: only looked up for players who show them.
    let to_lookup: Vec<String> = roster
        .entries
        .iter()
        .filter(|e| !hidden(e) && e.name_hint.is_none())
        .map(|e| e.puuid.clone())
        .collect();
    let names: HashMap<String, (String, String)> = if to_lookup.is_empty() {
        HashMap::new()
    } else {
        c.remote
            .names(&to_lookup)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|n| !n.game_name.is_empty())
            .map(|n| (n.puuid, (n.game_name, n.tag_line)))
            .collect()
    };

    let mut players: Vec<LivePlayer> = roster
        .entries
        .iter()
        .map(|e| {
            let is_hidden = hidden(e);
            let name = if is_hidden { None } else { e.name_hint.clone().or_else(|| names.get(&e.puuid).cloned()) };
            LivePlayer {
                puuid: e.puuid.clone(),
                team_id: e.team_id.clone(),
                is_me: e.puuid == me,
                is_ally: my_team.as_ref() == Some(&e.team_id),
                agent_id: e.agent_id.clone(),
                agent_locked: e.locked,
                hidden: is_hidden,
                game_name: name.as_ref().map(|n| n.0.clone()),
                tag_line: name.map(|n| n.1),
                level: if e.hide_level && e.puuid != me { None } else { e.level },
                party: parties.get(&e.puuid).and_then(|p| party_numbers.get(p)).copied(),
                rank: None,
                rank_failed: false,
                stats: None,
                stats_loading: true,
            }
        })
        .collect();
    // Allies first; you at the top of your team.
    players.sort_by_key(|p| (!p.is_ally, !p.is_me));

    LiveMatch {
        match_id,
        source,
        map_id: roster.map_id.clone(),
        queue_id: roster.queue_id.clone(),
        players,
        ended: false,
    }
}

/// Builds and publishes the match, then fetches ranks and stats for every player.
async fn start(
    c: &Clients,
    caches: &Arc<Caches>,
    tx: &Arc<watch::Sender<Option<LiveMatch>>>,
    match_id: String,
    source: LiveSource,
    roster: &Roster,
    tasks: &mut JoinSet<()>,
) -> Arc<Shared> {
    let m = build(c, match_id, source, roster).await;
    let puuids: Vec<String> = m.players.iter().map(|p| p.puuid.clone()).collect();
    let shared = Arc::new(Shared { m: Mutex::new(m), tx: tx.clone() });
    shared.publish();

    for puuid in puuids {
        let (c, caches, shared) = (c.clone(), caches.clone(), shared.clone());
        tasks.spawn(async move {
            match rank(&c, &caches, &puuid).await {
                Ok(r) => shared.update(&puuid, |p| p.rank = Some(r)),
                Err(_) => shared.update(&puuid, |p| p.rank_failed = true),
            }
            let s = recent_stats(&c, &caches, &puuid).await.ok().flatten();
            shared.update(&puuid, |p| {
                p.stats = s;
                p.stats_loading = false;
            });
        });
    }
    shared
}

async fn load_live(
    c: Clients,
    caches: Arc<Caches>,
    tx: Arc<watch::Sender<Option<LiveMatch>>>,
    match_id: String,
    phase: Phase,
) {
    let source = if phase == Phase::Pregame { LiveSource::Pregame } else { LiveSource::InGame };
    let mut tasks = JoinSet::new();
    let mut shared: Option<Arc<Shared>> = None;
    loop {
        let roster = match source {
            LiveSource::Pregame => c.remote.pregame_match(&match_id).await.map(|v| parse_pregame(&v)),
            _ => c.remote.coregame_match(&match_id).await.map(|v| parse_coregame(&v)),
        };
        match (roster, &shared) {
            (Ok(r), None) => {
                shared = Some(start(&c, &caches, &tx, match_id.clone(), source, &r, &mut tasks).await);
            }
            (Ok(r), Some(sh)) => sh.update_agents(&r),
            (Err(_), _) => {} // retry on next poll
        }
        // A live match's roster and agents don't change; agent select does.
        if source == LiveSource::InGame && shared.is_some() {
            break;
        }
        tokio::time::sleep(PREGAME_POLL).await;
    }
    while tasks.join_next().await.is_some() {}
}

async fn load_preview(c: Clients, caches: Arc<Caches>, tx: Arc<watch::Sender<Option<LiveMatch>>>) -> Result<()> {
    let me = c.remote.puuid().to_string();
    let mut ids = c.remote.match_history(&me, 0, 1, Some("competitive")).await?;
    if ids.is_empty() {
        ids = c.remote.match_history(&me, 0, 1, None).await?;
    }
    let id = ids.into_iter().next().ok_or_else(|| RiotError::Parse("no matches in your history".into()))?;
    let roster = parse_details(&c.remote.match_details(&id).await?);
    let mut tasks = JoinSet::new();
    start(&c, &caches, &tx, id, LiveSource::Preview, &roster, &mut tasks).await;
    while tasks.join_next().await.is_some() {}
    Ok(())
}

// ---------------------------------------------------------------------------
// Tracker

struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[derive(PartialEq)]
enum TaskKey {
    Live(String, Phase),
    Preview,
}

/// Owns the live-match loader. Cheap to clone; all clones share state.
#[derive(Clone)]
pub struct LiveTracker {
    caches: Arc<Caches>,
    clients: watch::Receiver<Option<Clients>>,
    tx: Arc<watch::Sender<Option<LiveMatch>>>,
    task: Arc<Mutex<Option<(TaskKey, AbortOnDrop)>>>,
}

impl LiveTracker {
    pub fn new(clients: watch::Receiver<Option<Clients>>) -> (Self, watch::Receiver<Option<LiveMatch>>) {
        let (tx, rx) = watch::channel(None);
        let tracker = Self {
            caches: Arc::default(),
            clients,
            tx: Arc::new(tx),
            task: Arc::default(),
        };
        (tracker, rx)
    }

    /// Follows the watcher's status, starting and stopping loaders as matches come and go.
    pub async fn run(self, mut status: watch::Receiver<Status>) {
        loop {
            let s = status.borrow_and_update().clone();
            let want = match (s.phase, s.match_id) {
                (Phase::Pregame | Phase::InGame, Some(id)) => Some(TaskKey::Live(id, s.phase)),
                _ => None,
            };
            {
                let mut task = self.task.lock().unwrap();
                match want {
                    Some(key) if task.as_ref().map(|(k, _)| k) != Some(&key) => {
                        if let (TaskKey::Live(id, phase), Some(c)) = (&key, self.clients.borrow().clone()) {
                            let h = tokio::spawn(load_live(c, self.caches.clone(), self.tx.clone(), id.clone(), *phase));
                            *task = Some((key, AbortOnDrop(h)));
                        }
                    }
                    None if matches!(task.as_ref(), Some((TaskKey::Live(..), _))) => {
                        *task = None;
                        self.tx.send_modify(|m| {
                            if let Some(m) = m {
                                m.ended = true;
                            }
                        });
                    }
                    _ => {}
                }
            }
            if status.changed().await.is_err() {
                break;
            }
        }
    }

    /// Profile for you, or for a player in the match on screen who shows their name.
    /// Players who hide their name are refused, so a profile never reveals who they are.
    pub async fn profile(&self, puuid: &str) -> std::result::Result<Profile, String> {
        let c = self.clients.borrow().clone().ok_or("Valorant is not running.")?;
        let (name, tag) = if puuid == c.remote.puuid() {
            c.remote
                .names(&[puuid.to_string()])
                .await
                .ok()
                .and_then(|n| n.into_iter().next())
                .map(|n| (n.game_name, n.tag_line))
                .ok_or("Could not look up your Riot ID.")?
        } else {
            let player = self
                .tx
                .borrow()
                .as_ref()
                .and_then(|m| m.players.iter().find(|p| p.puuid == puuid).cloned())
                .ok_or("That player isn't in the match on screen.")?;
            if player.hidden {
                return Err("This player hides their name, so their profile stays private.".into());
            }
            player.game_name.zip(player.tag_line).ok_or("Name not loaded yet.")?
        };
        profile::load(&c, &self.caches, puuid, name, tag).await.map_err(|e| e.to_string())
    }

    /// Shows your last match in the Live tab. Refused while you are in a match.
    pub fn start_preview(&self) -> std::result::Result<(), String> {
        let mut task = self.task.lock().unwrap();
        if matches!(task.as_ref(), Some((TaskKey::Live(..), _))) {
            return Err("You're in a match right now.".into());
        }
        let c = self.clients.borrow().clone().ok_or("Valorant is not running.")?;
        let (caches, tx) = (self.caches.clone(), self.tx.clone());
        let err_tx = tx.clone();
        let h = tokio::spawn(async move {
            if let Err(e) = load_preview(c, caches, tx).await {
                eprintln!("preview failed: {e}");
                err_tx.send_replace(None);
            }
        });
        *task = Some((TaskKey::Preview, AbortOnDrop(h)));
        Ok(())
    }
}
