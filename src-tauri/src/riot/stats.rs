//! Per-player stats from match details.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

/// One player's line in one match.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MatchLine {
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub score: i64,
    pub rounds: i64,
    pub headshots: i64,
    pub bodyshots: i64,
    pub legshots: i64,
    pub won: bool,
    pub agent_id: Option<String>,
    pub team_id: String,
    /// Rounds won by this player's team / by the other team(s).
    pub rounds_won: i64,
    pub rounds_lost: i64,
    pub account_level: Option<i64>,
    pub player_card: Option<String>,
}

/// A finished match boiled down to what the tracker shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MatchSummary {
    pub match_id: String,
    pub map_id: Option<String>,
    pub queue_id: Option<String>,
    /// Unix milliseconds.
    pub started_at: i64,
    /// Every player's line, keyed by PUUID.
    pub lines: HashMap<String, MatchLine>,
}

pub fn summarize(details: &Value) -> MatchSummary {
    let info = details.get("matchInfo").cloned().unwrap_or(Value::Null);
    let text = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(String::from);
    MatchSummary {
        match_id: text(&info, "matchId").unwrap_or_default(),
        map_id: text(&info, "mapId"),
        queue_id: text(&info, "queueID"),
        started_at: info.get("gameStartMillis").and_then(|v| v.as_i64()).unwrap_or(0),
        lines: match_lines(details),
    }
}

/// Stats lines for every player in a match, keyed by PUUID.
pub fn match_lines(details: &Value) -> HashMap<String, MatchLine> {
    let int = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_i64()).unwrap_or(0);
    let arr = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_array()).cloned().unwrap_or_default();

    let teams = arr(details, "teams");
    let winners: Vec<String> = teams
        .iter()
        .filter(|t| t.get("won").and_then(|w| w.as_bool()).unwrap_or(false))
        .filter_map(|t| t.get("teamId")?.as_str().map(String::from))
        .collect();
    let rounds_won = |team: &str| {
        teams
            .iter()
            .find(|t| t.get("teamId").and_then(|v| v.as_str()) == Some(team))
            .map_or(0, |t| int(t, "roundsWon"))
    };
    let rounds_against = |team: &str| {
        teams
            .iter()
            .filter(|t| t.get("teamId").and_then(|v| v.as_str()) != Some(team))
            .map(|t| int(t, "roundsWon"))
            .max()
            .unwrap_or(0)
    };

    let mut lines: HashMap<String, MatchLine> = HashMap::new();
    for p in arr(details, "players") {
        let Some(puuid) = p.get("subject").and_then(|v| v.as_str()) else { continue };
        let stats = p.get("stats").cloned().unwrap_or(Value::Null);
        let team = p.get("teamId").and_then(|v| v.as_str()).unwrap_or_default();
        lines.insert(
            puuid.to_string(),
            MatchLine {
                kills: int(&stats, "kills"),
                deaths: int(&stats, "deaths"),
                assists: int(&stats, "assists"),
                score: int(&stats, "score"),
                rounds: int(&stats, "roundsPlayed"),
                won: winners.iter().any(|w| w == team),
                agent_id: p.get("characterId").and_then(|v| v.as_str()).map(str::to_lowercase),
                team_id: team.to_string(),
                rounds_won: rounds_won(team),
                rounds_lost: rounds_against(team),
                account_level: p.get("accountLevel").and_then(|v| v.as_i64()),
                player_card: p.get("playerCard").and_then(|v| v.as_str()).map(String::from),
                ..Default::default()
            },
        );
    }

    for round in arr(details, "roundResults") {
        for ps in arr(&round, "playerStats") {
            let Some(line) = ps.get("subject").and_then(|v| v.as_str()).and_then(|s| lines.get_mut(s)) else {
                continue;
            };
            for d in arr(&ps, "damage") {
                line.headshots += int(&d, "headshots");
                line.bodyshots += int(&d, "bodyshots");
                line.legshots += int(&d, "legshots");
            }
        }
    }
    lines
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecentStats {
    pub matches: u32,
    pub wins: u32,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub kd: f64,
    /// Headshot share of all hits, 0–100.
    pub hs_pct: Option<f64>,
    /// Average combat score.
    pub acs: Option<f64>,
}

pub fn aggregate(lines: &[MatchLine]) -> RecentStats {
    let sum = |f: fn(&MatchLine) -> i64| lines.iter().map(f).sum::<i64>();
    let (kills, deaths, assists) = (sum(|l| l.kills), sum(|l| l.deaths), sum(|l| l.assists));
    let hits = sum(|l| l.headshots + l.bodyshots + l.legshots);
    let rounds = sum(|l| l.rounds);
    RecentStats {
        matches: lines.len() as u32,
        wins: lines.iter().filter(|l| l.won).count() as u32,
        kills,
        deaths,
        assists,
        kd: kills as f64 / deaths.max(1) as f64,
        hs_pct: (hits > 0).then(|| sum(|l| l.headshots) as f64 * 100.0 / hits as f64),
        acs: (rounds > 0).then(|| sum(|l| l.score) as f64 / rounds as f64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn computes_lines_and_aggregate() {
        let details = json!({
            "teams": [{"teamId": "Blue", "won": true}, {"teamId": "Red", "won": false}],
            "players": [
                {"subject": "a", "teamId": "Blue", "stats": {"kills": 20, "deaths": 10, "assists": 4, "score": 5200, "roundsPlayed": 20}},
                {"subject": "b", "teamId": "Red", "stats": {"kills": 10, "deaths": 20, "assists": 2, "score": 2600, "roundsPlayed": 20}}
            ],
            "roundResults": [
                {"playerStats": [{"subject": "a", "damage": [{"headshots": 3, "bodyshots": 6, "legshots": 1}]}]}
            ]
        });
        let lines = match_lines(&details);
        let a = &lines["a"];
        assert!(a.won && !lines["b"].won);
        assert_eq!((a.headshots, a.bodyshots, a.legshots), (3, 6, 1));
        let s = aggregate(&[a.clone()]);
        assert_eq!(s.kd, 2.0);
        assert_eq!(s.hs_pct, Some(30.0));
        assert_eq!(s.acs, Some(260.0));
    }
}
