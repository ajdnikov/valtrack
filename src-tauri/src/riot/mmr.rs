//! Rank, peak rank and act win rate from the MMR endpoint.

use serde::Serialize;
use serde_json::Value;

use super::content::Content;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RankInfo {
    /// Current act tier (0 = unranked).
    pub tier: i64,
    pub rr: i64,
    pub wins: i64,
    pub games: i64,
    /// Highest tier with at least one win, in today's tier table.
    pub peak_tier: i64,
    /// e.g. "E8 A2"
    pub peak_act: Option<String>,
}

pub fn parse(mmr: &Value, content: &Content) -> RankInfo {
    let seasons = mmr
        .pointer("/QueueSkills/competitive/SeasonalInfoBySeasonID")
        .and_then(|v| v.as_object());
    let int = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_i64()).unwrap_or(0);

    // Current act: from content, else the act of the latest competitive update.
    let current_act = content
        .current_act()
        .map(|s| s.id.clone())
        .or_else(|| {
            mmr.pointer("/LatestCompetitiveUpdate/SeasonID")
                .and_then(|v| v.as_str())
                .map(str::to_lowercase)
        });

    let current = current_act.as_ref().and_then(|act| {
        seasons?.iter().find(|(id, _)| id.to_lowercase() == *act).map(|(_, v)| v)
    });
    let (tier, rr, wins, games) = match current {
        Some(c) => {
            let wins = c
                .get("NumberOfWinsWithPlacements")
                .and_then(|x| x.as_i64())
                .unwrap_or_else(|| int(c, "NumberOfWins"));
            (int(c, "CompetitiveTier"), int(c, "RankedRating"), wins, int(c, "NumberOfGames"))
        }
        None => (0, 0, 0, 0),
    };

    let mut peak_tier = 0;
    let mut peak_act = None;
    for (season_id, info) in seasons.into_iter().flatten() {
        let Some(by_tier) = info.get("WinsByTier").and_then(|v| v.as_object()) else { continue };
        let best = by_tier
            .iter()
            .filter(|(_, wins)| wins.as_i64().unwrap_or(0) > 0)
            .filter_map(|(t, _)| t.parse::<i64>().ok())
            .max();
        let Some(mut best) = best else { continue };
        if content.is_pre_ascendant(season_id) && best >= 21 {
            best += 3;
        }
        if best > peak_tier {
            peak_tier = best;
            peak_act = content.act_label(season_id);
        }
    }

    RankInfo { tier, rr, wins, games, peak_tier, peak_act }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_current_and_peak() {
        let content = Content::parse(&json!({"Seasons": [
            {"ID": "ep1", "Name": "EPISODE 1", "Type": "episode", "StartTime": "2020-06-02T00:00:00Z", "EndTime": "2021-01-12T00:00:00Z", "IsActive": false},
            {"ID": "old", "Name": "ACT I", "Type": "act", "StartTime": "2020-06-02T00:00:00Z", "EndTime": "2020-08-04T00:00:00Z", "IsActive": false},
            {"ID": "ep9", "Name": "EPISODE 9", "Type": "episode", "StartTime": "2024-06-25T00:00:00Z", "EndTime": "2025-01-08T00:00:00Z", "IsActive": true},
            {"ID": "NOW", "Name": "ACT I", "Type": "act", "StartTime": "2024-06-25T00:00:00Z", "EndTime": "2024-08-27T00:00:00Z", "IsActive": true}
        ]}));
        let mmr = json!({"QueueSkills": {"competitive": {"SeasonalInfoBySeasonID": {
            "old": {"CompetitiveTier": 21, "WinsByTier": {"21": 2, "20": 5}},
            "now": {"CompetitiveTier": 19, "RankedRating": 42, "NumberOfWinsWithPlacements": 11, "NumberOfGames": 20, "WinsByTier": {"19": 3}}
        }}}});
        let r = parse(&mmr, &content);
        assert_eq!((r.tier, r.rr, r.wins, r.games), (19, 42, 11, 20));
        // Old-table Immortal 1 (21) → today's Immortal 1 (24).
        assert_eq!(r.peak_tier, 24);
        assert_eq!(r.peak_act.as_deref(), Some("E1 A1"));
    }
}
