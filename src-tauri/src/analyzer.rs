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

pub struct Analyzer {
    store: Arc<Store>,
    cache: Mutex<HashMap<(String, String), Arc<MatchAnalysis>>>,
}

impl Analyzer {
    pub fn new(store: Arc<Store>) -> Self {
        Self { store, cache: Mutex::default() }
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
}
