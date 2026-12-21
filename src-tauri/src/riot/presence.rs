//! Decoding Valorant presence data from the local chat API.

use base64::Engine;
use serde::Serialize;
use serde_json::Value;

use super::local::RawPresence;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LoopState {
    Menus,
    Pregame,
    InGame,
    Unknown,
}

impl LoopState {
    fn parse(s: &str) -> Self {
        match s {
            "MENUS" => Self::Menus,
            "PREGAME" => Self::Pregame,
            "INGAME" => Self::InGame,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ValorantPresence {
    pub puuid: String,
    pub game_name: String,
    pub game_tag: String,
    pub loop_state: LoopState,
    pub party_id: Option<String>,
    pub map: Option<String>,
    pub queue_id: Option<String>,
    pub score_ally: Option<i64>,
    pub score_enemy: Option<i64>,
}

/// Finds the first value for `key` anywhere in the JSON tree.
/// Riot has moved presence fields around between patches (flat vs. nested
/// `matchPresenceData` / `partyPresenceData`), so a key search survives both.
fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|c| find(c, key))),
        Value::Array(arr) => arr.iter().find_map(|c| find(c, key)),
        _ => None,
    }
}

fn find_str(v: &Value, key: &str) -> Option<String> {
    find(v, key).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(String::from)
}

fn find_i64(v: &Value, key: &str) -> Option<i64> {
    find(v, key).and_then(|x| x.as_i64())
}

pub fn decode(raw: &RawPresence) -> Option<ValorantPresence> {
    if raw.product != "valorant" {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(raw.private.as_deref()?).ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    Some(ValorantPresence {
        puuid: raw.puuid.clone(),
        game_name: raw.game_name.clone(),
        game_tag: raw.game_tag.clone(),
        loop_state: find_str(&v, "sessionLoopState").map_or(LoopState::Unknown, |s| LoopState::parse(&s)),
        party_id: find_str(&v, "partyId"),
        map: find_str(&v, "matchMap"),
        queue_id: find_str(&v, "queueId"),
        score_ally: find_i64(&v, "partyOwnerMatchScoreAllyTeam"),
        score_enemy: find_i64(&v, "partyOwnerMatchScoreEnemyTeam"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(private_json: &str) -> RawPresence {
        RawPresence {
            puuid: "p1".into(),
            product: "valorant".into(),
            game_name: "Me".into(),
            game_tag: "EUW".into(),
            private: Some(base64::engine::general_purpose::STANDARD.encode(private_json)),
        }
    }

    #[test]
    fn decodes_flat_format() {
        let p = decode(&raw(r#"{"sessionLoopState":"INGAME","partyId":"abc","matchMap":"/Game/Maps/Ascent/Ascent","partyOwnerMatchScoreAllyTeam":5,"partyOwnerMatchScoreEnemyTeam":3}"#)).unwrap();
        assert_eq!(p.loop_state, LoopState::InGame);
        assert_eq!(p.party_id.as_deref(), Some("abc"));
        assert_eq!(p.score_ally, Some(5));
    }

    #[test]
    fn decodes_nested_format() {
        let p = decode(&raw(r#"{"matchPresenceData":{"sessionLoopState":"PREGAME","queueId":"competitive"},"partyPresenceData":{"partyId":"xyz"}}"#)).unwrap();
        assert_eq!(p.loop_state, LoopState::Pregame);
        assert_eq!(p.queue_id.as_deref(), Some("competitive"));
        assert_eq!(p.party_id.as_deref(), Some("xyz"));
    }
}
