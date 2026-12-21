//! A player's profile: rank by act, recent matches, most-played agents.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
use tokio::task::JoinSet;

use super::error::Result;
use super::live::{Caches, Clients, match_summary};
use super::mmr::{self, RankInfo};
use super::stats::{self, RecentStats};

/// How many recent competitive matches a profile shows.
pub const PROFILE_MATCHES: u32 = 10;

#[derive(Debug, Clone, Serialize)]
pub struct ProfileMatch {
    pub match_id: String,
    pub started_at: i64,
    pub map_id: Option<String>,
    pub queue_id: Option<String>,
    pub agent_id: Option<String>,
    /// "win", "loss" or "draw"
    pub result: &'static str,
    pub rounds_won: i64,
    pub rounds_lost: i64,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub acs: Option<f64>,
    pub hs_pct: Option<f64>,
    pub rr_change: Option<i64>,
    pub tier_after: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentSummary {
    pub agent_id: String,
    pub matches: u32,
    pub wins: u32,
    pub kd: f64,
    pub acs: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActRank {
    pub label: Option<String>,
    pub start: String,
    /// Final tier of the act (current tier for the running act).
    pub tier: i64,
    pub peak_tier: i64,
    pub wins: i64,
    pub games: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Profile {
    pub puuid: String,
    pub game_name: String,
    pub tag_line: String,
    pub is_me: bool,
    pub account_level: Option<i64>,
    pub player_card: Option<String>,
    pub rank: RankInfo,
    pub acts: Vec<ActRank>,
    pub summary: Option<RecentStats>,
    pub agents: Vec<AgentSummary>,
    pub matches: Vec<ProfileMatch>,
}

fn acts(mmr: &Value, c: &Clients) -> Vec<ActRank> {
    let int = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_i64()).unwrap_or(0);
    let Some(seasons) = mmr.pointer("/QueueSkills/competitive/SeasonalInfoBySeasonID").and_then(|v| v.as_object())
    else {
        return Vec::new();
    };
    let mut out: Vec<ActRank> = seasons
        .iter()
        .filter(|(_, v)| int(v, "NumberOfGames") > 0)
        .map(|(id, v)| {
            let shift = |t: i64| if c.content.is_pre_ascendant(id) && t >= 21 { t + 3 } else { t };
            let peak = v
                .get("WinsByTier")
                .and_then(|w| w.as_object())
                .and_then(|w| {
                    w.iter()
                        .filter(|(_, n)| n.as_i64().unwrap_or(0) > 0)
                        .filter_map(|(t, _)| t.parse::<i64>().ok())
                        .max()
                })
                .unwrap_or(0);
            let wins = v
                .get("NumberOfWinsWithPlacements")
                .and_then(|x| x.as_i64())
                .unwrap_or_else(|| int(v, "NumberOfWins"));
            ActRank {
                label: c.content.act_label(id),
                start: c.content.season(id).map(|s| s.start.clone()).unwrap_or_default(),
                tier: shift(int(v, "CompetitiveTier")),
                peak_tier: shift(peak),
                wins,
                games: int(v, "NumberOfGames"),
            }
        })
        .collect();
    out.sort_by(|a, b| b.start.cmp(&a.start));
    out
}

pub async fn load(c: &Clients, caches: &Arc<Caches>, puuid: &str, game_name: String, tag_line: String) -> Result<Profile> {
    let mmr_raw = c.remote.mmr(puuid).await?;
    let rank = mmr::parse(&mmr_raw, &c.content);
    let acts = acts(&mmr_raw, c);

    // RR change per match.
    let rr: HashMap<String, (i64, i64)> = c
        .remote
        .competitive_updates(puuid, 0, PROFILE_MATCHES)
        .await
        .ok()
        .and_then(|v| v.get("Matches").and_then(|m| m.as_array()).cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|m| {
            let id = m.get("MatchID")?.as_str()?.to_string();
            let earned = m.get("RankedRatingEarned")?.as_i64()?;
            let tier = m.get("TierAfterUpdate").and_then(|t| t.as_i64()).unwrap_or(0);
            Some((id, (earned, tier)))
        })
        .collect();

    // Match summaries, fetched in parallel (the client limits concurrency).
    let ids = c.remote.match_history(puuid, 0, PROFILE_MATCHES, Some("competitive")).await?;
    let mut set = JoinSet::new();
    for (i, id) in ids.iter().enumerate() {
        let (c, caches, id) = (c.clone(), caches.clone(), id.clone());
        set.spawn(async move { (i, match_summary(&c, &caches, &id).await) });
    }
    let mut summaries = Vec::new();
    while let Some(Ok((i, res))) = set.join_next().await {
        if let Ok(s) = res {
            summaries.push((i, s));
        }
    }
    summaries.sort_by_key(|(i, _)| *i);

    let mut matches = Vec::new();
    let mut lines = Vec::new();
    let mut agents: HashMap<String, Vec<stats::MatchLine>> = HashMap::new();
    let (mut level, mut card) = (None, None);
    for (_, s) in &summaries {
        let Some(line) = s.lines.get(puuid) else { continue };
        if level.is_none() {
            level = line.account_level;
            card = line.player_card.clone();
        }
        let one = stats::aggregate(std::slice::from_ref(line));
        let (rr_change, tier_after) = rr.get(&s.match_id).map_or((None, None), |(e, t)| (Some(*e), Some(*t)));
        matches.push(ProfileMatch {
            match_id: s.match_id.clone(),
            started_at: s.started_at,
            map_id: s.map_id.clone(),
            queue_id: s.queue_id.clone(),
            agent_id: line.agent_id.clone(),
            result: if line.won {
                "win"
            } else if line.rounds_won == line.rounds_lost {
                "draw"
            } else {
                "loss"
            },
            rounds_won: line.rounds_won,
            rounds_lost: line.rounds_lost,
            kills: line.kills,
            deaths: line.deaths,
            assists: line.assists,
            acs: one.acs,
            hs_pct: one.hs_pct,
            rr_change,
            tier_after,
        });
        lines.push(line.clone());
        if let Some(a) = &line.agent_id {
            agents.entry(a.clone()).or_default().push(line.clone());
        }
    }

    let mut agents: Vec<AgentSummary> = agents
        .into_iter()
        .map(|(agent_id, ls)| {
            let s = stats::aggregate(&ls);
            AgentSummary { agent_id, matches: s.matches, wins: s.wins, kd: s.kd, acs: s.acs }
        })
        .collect();
    agents.sort_by(|a, b| b.matches.cmp(&a.matches).then(b.wins.cmp(&a.wins)));

    Ok(Profile {
        puuid: puuid.to_string(),
        game_name,
        tag_line,
        is_me: puuid == c.remote.puuid(),
        account_level: level,
        player_card: card,
        rank,
        acts,
        summary: (!lines.is_empty()).then(|| stats::aggregate(&lines)),
        agents,
        matches,
    })
}
