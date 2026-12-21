//! Runs analysis on saved matches, with an in-memory cache, and builds the multi-match
//! death report used by "Why I died" and the Map review heatmap.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::analysis::{self, MatchAnalysis, Pos};
use crate::storage::Store;

#[derive(Debug, Clone, Serialize)]
pub struct DeathPoint {
    pub match_id: String,
    pub started_at: i64,
    pub round: u32,
    pub side: Option<&'static str>,
    pub pos: Pos,
    pub killer_pos: Option<Pos>,
    pub killer_agent: Option<String>,
    pub weapon: Option<String>,
    pub damage_type: String,
    pub tags: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct KillPoint {
    pub match_id: String,
    pub round: u32,
    pub side: Option<&'static str>,
    pub pos: Pos,
    pub my_pos: Option<Pos>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DeathReport {
    pub matches: usize,
    pub rounds: usize,
    pub deaths: Vec<DeathPoint>,
    pub kills: Vec<KillPoint>,
    pub tag_counts: BTreeMap<&'static str, usize>,
    /// Opening duels you took: (won, lost).
    pub opening_duels: (usize, usize),
}

/// Your record against one player across earlier saved matches.
#[derive(Debug, Clone, Serialize, Default)]
pub struct HeadToHead {
    pub enemy: String,
    /// Matches where you were on opposite teams.
    pub matches: usize,
    pub kills: i64,
    pub deaths: i64,
    pub headshots: i64,
    pub hits: i64,
    /// Unix milliseconds of the most recent of those matches.
    pub last_played: i64,
}

/// Per-match 1v1 totals, small enough to keep for every saved match.
#[derive(Clone)]
struct DuelLine {
    enemy: String,
    kills: i64,
    deaths: i64,
    headshots: i64,
    hits: i64,
}

/// How many recent saved matches the head-to-head lookup reads.
const HEAD_TO_HEAD_MATCHES: usize = 400;

pub struct Analyzer {
    store: Arc<Store>,
    cache: Mutex<HashMap<(String, String), Arc<MatchAnalysis>>>,
    duel_cache: Mutex<HashMap<(String, String), Arc<Vec<DuelLine>>>>,
}

impl Analyzer {
    pub fn new(store: Arc<Store>) -> Self {
        Self { store, cache: Mutex::default(), duel_cache: Mutex::default() }
    }

    pub fn analysis(&self, owner: &str, match_id: &str) -> Result<Arc<MatchAnalysis>> {
        let key = (owner.to_string(), match_id.to_string());
        if let Some(a) = self.cache.lock().unwrap().get(&key) {
            return Ok(a.clone());
        }
        let raw = self.store.load_raw(match_id).context("match file not found")?;
        let mut a = analysis::analyze(&raw, owner).context("you are not a player in this match")?;
        if a.match_id.is_empty() {
            a.match_id = match_id.to_string();
        }
        let a = Arc::new(a);
        self.cache.lock().unwrap().insert(key, a.clone());
        Ok(a)
    }

    /// Your deaths and kills across your last `limit` saved matches (optionally one map / queue).
    pub fn report(&self, owner: &str, map: Option<&str>, queue: Option<&str>, limit: usize) -> Result<DeathReport> {
        let matches: Vec<_> = self
            .store
            .list(owner)?
            .into_iter()
            .filter(|m| map.is_none_or(|x| m.map_id.as_deref() == Some(x)))
            .filter(|m| queue.is_none_or(|q| m.queue_id.as_deref() == Some(q)))
            .take(limit)
            .collect();
        let mut r = DeathReport::default();
        for m in &matches {
            let Ok(a) = self.analysis(owner, &m.match_id) else { continue };
            r.matches += 1;
            r.rounds += a.rounds.len();
            for d in &a.my_deaths {
                for t in &d.tags {
                    *r.tag_counts.entry(t).or_default() += 1;
                }
                r.deaths.push(DeathPoint {
                    match_id: a.match_id.clone(),
                    started_at: a.started_at,
                    round: d.round,
                    side: d.side,
                    pos: d.my_pos,
                    killer_pos: d.killer_pos,
                    killer_agent: d.killer_agent.clone(),
                    weapon: d.weapon.clone(),
                    damage_type: d.damage_type.clone(),
                    tags: d.tags.clone(),
                });
            }
            for k in a.kills.iter().filter(|k| k.killer == a.me) {
                let side = a.rounds.iter().find(|x| x.num == k.round).and_then(|x| x.attackers.as_ref()).map(|t| {
                    if *t == a.my_team { "attack" } else { "defense" }
                });
                if k.first_of_round {
                    r.opening_duels.0 += 1;
                }
                r.kills.push(KillPoint { match_id: a.match_id.clone(), round: k.round, side, pos: k.victim_pos, my_pos: k.killer_pos });
            }
            r.opening_duels.1 += a.my_deaths.iter().filter(|d| d.tags.contains(&"first_death")).count();
        }
        Ok(r)
    }

    /// 1v1 totals for one saved match, without keeping the full analysis in memory.
    fn duel_lines(&self, owner: &str, match_id: &str) -> Result<Arc<Vec<DuelLine>>> {
        let key = (owner.to_string(), match_id.to_string());
        if let Some(d) = self.duel_cache.lock().unwrap().get(&key) {
            return Ok(d.clone());
        }
        let cached = self.cache.lock().unwrap().get(&key).cloned();
        let a = match cached {
            Some(a) => a,
            None => {
                let raw = self.store.load_raw(match_id).context("match file not found")?;
                Arc::new(analysis::analyze(&raw, owner).context("you are not a player in this match")?)
            }
        };
        let lines = Arc::new(
            a.duels
                .iter()
                .map(|d| DuelLine { enemy: d.enemy.clone(), kills: d.kills, deaths: d.deaths, headshots: d.headshots, hits: d.hits })
                .collect::<Vec<_>>(),
        );
        self.duel_cache.lock().unwrap().insert(key, lines.clone());
        Ok(lines)
    }

    /// Your kills and deaths against each of `enemies` across earlier saved matches
    /// (`exclude` skips the current match). Players you never met are left out.
    pub fn head_to_head(&self, owner: &str, enemies: &[String], exclude: Option<&str>) -> Result<Vec<HeadToHead>> {
        let mut out: HashMap<&str, HeadToHead> = HashMap::new();
        for m in self.store.list(owner)?.into_iter().take(HEAD_TO_HEAD_MATCHES) {
            if Some(m.match_id.as_str()) == exclude {
                continue;
            }
            let Ok(lines) = self.duel_lines(owner, &m.match_id) else { continue };
            for l in lines.iter() {
                let Some(e) = enemies.iter().find(|e| **e == l.enemy) else { continue };
                let h = out.entry(e.as_str()).or_insert_with(|| HeadToHead { enemy: e.clone(), ..Default::default() });
                h.matches += 1;
                h.kills += l.kills;
                h.deaths += l.deaths;
                h.headshots += l.headshots;
                h.hits += l.hits;
                h.last_played = h.last_played.max(m.started_at);
            }
        }
        Ok(out.into_values().collect())
    }
}
