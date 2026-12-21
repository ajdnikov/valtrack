//! Acts and episodes from the content service.

use serde::Serialize;
use serde_json::Value;

/// Episode 5 Act 1 introduced Ascendant, shifting Immortal/Radiant tier numbers up by 3.
const ASCENDANT_INTRODUCED: &str = "2022-06-22";

#[derive(Debug, Clone, Serialize)]
pub struct Season {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// ISO 8601, e.g. "2024-01-09T00:00:00Z".
    pub start: String,
    pub end: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Content {
    pub seasons: Vec<Season>,
}

impl Content {
    pub fn parse(v: &Value) -> Self {
        let s = |x: &Value, k: &str| x.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let seasons = v
            .get("Seasons")
            .and_then(|s| s.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|x| Season {
                        id: s(x, "ID").to_lowercase(),
                        name: s(x, "Name"),
                        kind: s(x, "Type"),
                        start: s(x, "StartTime"),
                        end: s(x, "EndTime"),
                        is_active: x.get("IsActive").and_then(|v| v.as_bool()).unwrap_or(false),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self { seasons }
    }

    pub fn current_act(&self) -> Option<&Season> {
        self.seasons.iter().find(|s| s.kind == "act" && s.is_active)
    }

    pub fn season(&self, id: &str) -> Option<&Season> {
        let id = id.to_lowercase();
        self.seasons.iter().find(|s| s.id == id)
    }

    /// Short label for an act: "E5 A1" for numbered episodes, "V27 A4" for year-named ones.
    pub fn act_label(&self, id: &str) -> Option<String> {
        let act = self.season(id).filter(|s| s.kind == "act")?;
        let ep = self
            .seasons
            .iter()
            .find(|e| e.kind == "episode" && e.start <= act.start && act.start < e.end)?;
        let ep_label = match ep.name.strip_prefix("EPISODE ") {
            Some(n) => format!("E{}", n.trim()),
            None => ep.name.clone(),
        };
        let act_num = act.name.strip_prefix("ACT ").and_then(roman).map(|n| n.to_string()).unwrap_or_else(|| act.name.clone());
        Some(format!("{ep_label} A{act_num}"))
    }

    /// Whether an act used the old tier table (before Ascendant existed).
    pub fn is_pre_ascendant(&self, id: &str) -> bool {
        self.season(id).is_some_and(|s| !s.start.is_empty() && s.start.as_str() < ASCENDANT_INTRODUCED)
    }
}

fn roman(s: &str) -> Option<u32> {
    let val = |c| match c {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        _ => None,
    };
    let digits: Vec<u32> = s.trim().chars().map(val).collect::<Option<_>>()?;
    let mut total = 0;
    for (i, d) in digits.iter().enumerate() {
        if digits.get(i + 1).is_some_and(|next| next > d) { total -= *d as i32 } else { total += *d as i32 }
    }
    u32::try_from(total).ok().filter(|n| *n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn labels_numbered_and_year_episodes() {
        let c = Content::parse(&json!({"Seasons": [
            {"ID": "e5", "Name": "EPISODE 5", "Type": "episode", "StartTime": "2022-06-22T00:00:00Z", "EndTime": "2023-01-10T00:00:00Z"},
            {"ID": "e5a2", "Name": "ACT II", "Type": "act", "StartTime": "2022-08-23T00:00:00Z", "EndTime": "2022-10-18T00:00:00Z"},
            {"ID": "v27", "Name": "V27", "Type": "episode", "StartTime": "2027-06-23T00:00:00Z", "EndTime": "2028-01-05T00:00:00Z"},
            {"ID": "v27a4", "Name": "ACT IV", "Type": "act", "StartTime": "2027-06-23T00:00:00Z", "EndTime": "2027-08-18T00:00:00Z"}
        ]}));
        assert_eq!(c.act_label("e5a2").as_deref(), Some("E5 A2"));
        assert_eq!(c.act_label("V27A4").as_deref(), Some("V27 A4"));
    }
}
