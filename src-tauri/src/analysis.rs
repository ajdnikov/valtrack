//! Match analysis from Riot's match details: scoreboard, your 1v1s, every kill with
//! everyone's position at that moment, and tags explaining each of your deaths.
//!
//! Names: only you and your party are named. Finished matches don't say who chose to
//! hide their name, so everyone else is shown by agent.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

/// A teammate killing your killer within this time counts as a trade.
const TRADE_WINDOW_MS: i64 = 3_000;
/// No teammate within this distance (game units; 100 = 1 m) = isolated.
const ISOLATED_UNITS: f64 = 1_500.0;
const LONG_RANGE_UNITS: f64 = 2_500.0;
const CLOSE_RANGE_UNITS: f64 = 500.0;
/// Your view more than this far from the killer's direction = caught facing away.
const FACING_AWAY_DEG: f64 = 100.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Pos {
    pub x: f64,
    pub y: f64,
}

impl Pos {
    fn dist(&self, o: &Pos) -> f64 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2)).sqrt()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerPos {
    pub puuid: String,
    pub team: String,
    pub pos: Pos,
    pub view: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct KillEvent {
    pub round: u32,
    pub time_ms: i64,
    pub killer: String,
    pub victim: String,
    pub killer_team: String,
    pub victim_team: String,
    /// Weapon UUID (lowercase) for gun kills.
    pub weapon: Option<String>,
    /// "Weapon", "Ability", "Bomb", "Melee", "Fall", …
    pub damage_type: String,
    /// For ability kills: "Ability1", "Ultimate", …
    pub ability: Option<String>,
    pub victim_pos: Pos,
    pub killer_pos: Option<Pos>,
    /// Everyone alive at the moment of the kill.
    pub positions: Vec<PlayerPos>,
    pub assistants: Vec<String>,
    pub first_of_round: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RoundInfo {
    pub num: u32,
    pub winning_team: String,
    /// e.g. "Eliminated", "Bomb detonated", "Bomb defused", "Round timer expired"
    pub result: String,
    pub attackers: Option<String>,
    pub plant_time: Option<i64>,
    pub plant_site: Option<String>,
    pub plant_pos: Option<Pos>,
    pub defuse_time: Option<i64>,
    pub my_loadout: Option<i64>,
    pub my_weapon: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerRow {
    pub puuid: String,
    pub team: String,
    pub agent_id: Option<String>,
    /// Only for you and your party.
    pub name: Option<String>,
    pub is_me: bool,
    pub in_my_party: bool,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub acs: Option<f64>,
    pub hs_pct: Option<f64>,
    pub damage: i64,
    pub first_kills: i64,
    pub first_deaths: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DuelEvent {
    pub round: u32,
    pub time_ms: i64,
    pub won: bool,
    pub weapon: Option<String>,
    pub damage_type: String,
    pub opening: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Duel {
    pub enemy: String,
    pub agent_id: Option<String>,
    pub kills: i64,
    pub deaths: i64,
    pub damage_dealt: i64,
    pub damage_taken: i64,
    pub headshots: i64,
    pub hits: i64,
    pub opening_kills: i64,
    pub opening_deaths: i64,
    pub events: Vec<DuelEvent>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeathInsight {
    pub round: u32,
    pub time_ms: i64,
    pub killer: String,
    pub killer_agent: Option<String>,
    pub weapon: Option<String>,
    pub damage_type: String,
    pub ability: Option<String>,
    pub my_pos: Pos,
    pub killer_pos: Option<Pos>,
    pub distance_m: Option<f64>,
    pub allies_alive: usize,
    pub enemies_alive: usize,
    pub my_loadout: Option<i64>,
    pub killer_loadout: Option<i64>,
    pub side: Option<&'static str>,
    pub traded: bool,
    /// See `tag_label` on the frontend: first_death, not_traded, traded, isolated,
    /// outnumbered, facing_away, gun_disadvantage, post_plant, long_range, close_range.
    pub tags: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MatchAnalysis {
    pub match_id: String,
    pub map_id: Option<String>,
    pub queue_id: Option<String>,
    pub started_at: i64,
    pub me: String,
    pub my_team: String,
    pub result: &'static str,
    pub rounds_won: i64,
    pub rounds_lost: i64,
    pub players: Vec<PlayerRow>,
    pub rounds: Vec<RoundInfo>,
    pub kills: Vec<KillEvent>,
    pub duels: Vec<Duel>,
    pub my_deaths: Vec<DeathInsight>,
}

// ---------------------------------------------------------------------------

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).filter(|x| !x.is_empty()).map(String::from)
}
fn i(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64()).unwrap_or(0)
}
fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
}
fn pos(v: Option<&Value>) -> Option<Pos> {
    let v = v?;
    Some(Pos { x: v.get("x")?.as_f64()?, y: v.get("y")?.as_f64()? })
}

/// Riot's `viewRadians` as a direction in map coordinates. Verified against real matches:
/// killers' views point at their victims under this convention.
pub fn view_dir(rad: f64) -> (f64, f64) {
    (rad.cos(), rad.sin())
}

/// Angle in degrees between a view direction and the direction from `from` to `to`.
fn view_angle(from: &Pos, view: f64, to: &Pos) -> f64 {
    let (vx, vy) = view_dir(view);
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 {
        return 0.0;
    }
    let cos = ((vx * dx + vy * dy) / len).clamp(-1.0, 1.0);
    cos.acos().to_degrees()
}

/// Rounds per half by mode (overtime alternates sides every round).
fn half_length(queue: Option<&str>) -> u32 {
    match queue {
        Some("swiftplay") => 4,
        Some("spikerush") => 3,
        _ => 12,
    }
}

pub fn analyze(details: &Value, me: &str) -> Option<MatchAnalysis> {
    let info = details.get("matchInfo").cloned().unwrap_or(Value::Null);
    let queue = s(&info, "queueID");
    let players = arr(details, "players");
    let me_v = players.iter().find(|p| s(p, "subject").as_deref() == Some(me))?;
    let my_team = s(me_v, "teamId").unwrap_or_default();
    let my_party = s(me_v, "partyId");

    let team_of: HashMap<String, String> = players
        .iter()
        .filter_map(|p| Some((s(p, "subject")?, s(p, "teamId").unwrap_or_default())))
        .collect();
    let agent_of: HashMap<String, Option<String>> = players
        .iter()
        .filter_map(|p| Some((s(p, "subject")?, s(p, "characterId").map(|a| a.to_lowercase()))))
        .collect();
    let team = |p: &str| team_of.get(p).cloned().unwrap_or_default();

    // --- Sides: infer which team attacked first from plants, else assume Red.
    let half = half_length(queue.as_deref());
    let rounds_v = arr(details, "roundResults");
    let other_team = |t: &str| {
        team_of.values().find(|x| x.as_str() != t).cloned().unwrap_or_else(|| if t == "Red" { "Blue".into() } else { "Red".into() })
    };
    let first_half_side = |r: u32| -> bool {
        // true = the "first attackers" team attacks this round.
        if r < half {
            true
        } else if r < 2 * half {
            false
        } else {
            (r - 2 * half) % 2 == 0
        }
    };
    let first_attackers = rounds_v
        .iter()
        .find_map(|r| {
            let planter = s(r, "bombPlanter")?;
            let num = i(r, "roundNum") as u32;
            let t = team(&planter);
            Some(if first_half_side(num) { t } else { other_team(&t) })
        })
        .unwrap_or_else(|| "Red".into());
    let has_sides = !matches!(queue.as_deref(), Some("deathmatch" | "ggteam" | "hurm" | "snowball"));
    let attackers_in = |r: u32| -> Option<String> {
        has_sides.then(|| if first_half_side(r) { first_attackers.clone() } else { other_team(&first_attackers) })
    };

    // --- Rounds, kills, damage, economy.
    let mut rounds = Vec::new();
    let mut kills: Vec<KillEvent> = Vec::new();
    // (dealer, receiver) -> (damage, headshots, hits)
    let mut damage: HashMap<(String, String), (i64, i64, i64)> = HashMap::new();
    let mut loadout: HashMap<(u32, String), i64> = HashMap::new();

    for r in rounds_v {
        let num = i(r, "roundNum") as u32;
        let mut round_kills = Vec::new();
        let mut my_loadout = None;
        let mut my_weapon = None;
        for ps in arr(r, "playerStats") {
            let subject = s(ps, "subject").unwrap_or_default();
            if let Some(econ) = ps.get("economy") {
                loadout.insert((num, subject.clone()), i(econ, "loadoutValue"));
                if subject == me {
                    my_loadout = Some(i(econ, "loadoutValue"));
                    my_weapon = s(econ, "weapon").map(|w| w.to_lowercase());
                }
            }
            for d in arr(ps, "damage") {
                let e = damage.entry((subject.clone(), s(d, "receiver").unwrap_or_default())).or_default();
                e.0 += i(d, "damage");
                e.1 += i(d, "headshots");
                e.2 += i(d, "headshots") + i(d, "bodyshots") + i(d, "legshots");
            }
            for k in arr(ps, "kills") {
                let fd = k.get("finishingDamage").cloned().unwrap_or(Value::Null);
                let damage_type = s(&fd, "damageType").unwrap_or_else(|| "Unknown".into());
                let item = s(&fd, "damageItem");
                let (weapon, ability) = if damage_type == "Weapon" {
                    (item.map(|w| w.to_lowercase()), None)
                } else {
                    (None, item)
                };
                let killer = s(k, "killer").unwrap_or_default();
                let victim = s(k, "victim").unwrap_or_default();
                let positions: Vec<PlayerPos> = arr(k, "playerLocations")
                    .iter()
                    .filter_map(|pl| {
                        let p = s(pl, "subject")?;
                        Some(PlayerPos {
                            team: team(&p),
                            pos: pos(pl.get("location"))?,
                            view: pl.get("viewRadians").and_then(|v| v.as_f64()).unwrap_or(0.0),
                            puuid: p,
                        })
                    })
                    .collect();
                round_kills.push(KillEvent {
                    round: num,
                    time_ms: i(k, "roundTime"),
                    killer_pos: positions.iter().find(|p| p.puuid == killer).map(|p| p.pos),
                    killer_team: team(&killer),
                    victim_team: team(&victim),
                    victim_pos: pos(k.get("victimLocation")).unwrap_or(Pos { x: 0.0, y: 0.0 }),
                    killer,
                    victim,
                    weapon,
                    damage_type,
                    ability,
                    positions,
                    assistants: arr(k, "assistants").iter().filter_map(|a| a.as_str().map(String::from)).collect(),
                    first_of_round: false,
                });
            }
        }
        round_kills.sort_by_key(|k| k.time_ms);
        if let Some(first) = round_kills.first_mut() {
            first.first_of_round = true;
        }
        kills.extend(round_kills);
        rounds.push(RoundInfo {
            num,
            winning_team: s(r, "winningTeam").unwrap_or_default(),
            result: s(r, "roundResult").unwrap_or_default(),
            attackers: attackers_in(num),
            plant_time: s(r, "bombPlanter").map(|_| i(r, "plantRoundTime")),
            plant_site: s(r, "plantSite"),
            plant_pos: s(r, "bombPlanter").and(pos(r.get("plantLocation"))),
            defuse_time: s(r, "bombDefuser").map(|_| i(r, "defuseRoundTime")),
            my_loadout,
            my_weapon,
        });
    }

    // --- Scoreboard.
    let rounds_played = rounds.len().max(1) as f64;
    let mut rows: Vec<PlayerRow> = players
        .iter()
        .filter_map(|p| {
            let puuid = s(p, "subject")?;
            let st = p.get("stats").cloned().unwrap_or(Value::Null);
            let (dmg, hs, hits) = damage
                .iter()
                .filter(|((d, _), _)| *d == puuid)
                .fold((0, 0, 0), |a, (_, v)| (a.0 + v.0, a.1 + v.1, a.2 + v.2));
            let is_me = puuid == me;
            let in_my_party = is_me || (my_party.is_some() && s(p, "partyId") == my_party);
            let rp = (i(&st, "roundsPlayed") as f64).max(1.0).min(rounds_played.max(1.0));
            Some(PlayerRow {
                team: s(p, "teamId").unwrap_or_default(),
                agent_id: s(p, "characterId").map(|a| a.to_lowercase()),
                name: in_my_party.then(|| format!("{}#{}", s(p, "gameName").unwrap_or_default(), s(p, "tagLine").unwrap_or_default())),
                is_me,
                in_my_party,
                kills: i(&st, "kills"),
                deaths: i(&st, "deaths"),
                assists: i(&st, "assists"),
                acs: (i(&st, "roundsPlayed") > 0).then(|| i(&st, "score") as f64 / rp),
                hs_pct: (hits > 0).then(|| hs as f64 * 100.0 / hits as f64),
                damage: dmg,
                first_kills: kills.iter().filter(|k| k.first_of_round && k.killer == puuid).count() as i64,
                first_deaths: kills.iter().filter(|k| k.first_of_round && k.victim == puuid).count() as i64,
                puuid,
            })
        })
        .collect();
    rows.sort_by(|a, b| (a.team != my_team).cmp(&(b.team != my_team)).then(b.acs.partial_cmp(&a.acs).unwrap_or(std::cmp::Ordering::Equal)));

    // --- Your 1v1s.
    let mut duels: Vec<Duel> = rows
        .iter()
        .filter(|r| r.team != my_team)
        .map(|r| {
            let dealt = damage.get(&(me.to_string(), r.puuid.clone())).copied().unwrap_or_default();
            let taken = damage.get(&(r.puuid.clone(), me.to_string())).copied().unwrap_or_default();
            let events: Vec<DuelEvent> = kills
                .iter()
                .filter(|k| (k.killer == me && k.victim == r.puuid) || (k.killer == r.puuid && k.victim == me))
                .map(|k| DuelEvent {
                    round: k.round,
                    time_ms: k.time_ms,
                    won: k.killer == me,
                    weapon: k.weapon.clone(),
                    damage_type: k.damage_type.clone(),
                    opening: k.first_of_round,
                })
                .collect();
            Duel {
                enemy: r.puuid.clone(),
                agent_id: r.agent_id.clone(),
                kills: events.iter().filter(|e| e.won).count() as i64,
                deaths: events.iter().filter(|e| !e.won).count() as i64,
                damage_dealt: dealt.0,
                damage_taken: taken.0,
                headshots: dealt.1,
                hits: dealt.2,
                opening_kills: events.iter().filter(|e| e.won && e.opening).count() as i64,
                opening_deaths: events.iter().filter(|e| !e.won && e.opening).count() as i64,
                events,
            }
        })
        .collect();
    duels.sort_by(|a, b| (b.kills + b.deaths).cmp(&(a.kills + a.deaths)));

    // --- Why you died.
    let my_deaths = kills
        .iter()
        .filter(|k| k.victim == me)
        .map(|k| {
            let round = rounds.iter().find(|r| r.num == k.round);
            let my_view = k.positions.iter().find(|p| p.puuid == me).map(|p| p.view);
            let allies: Vec<&PlayerPos> = k.positions.iter().filter(|p| p.team == my_team && p.puuid != me).collect();
            let enemies = k.positions.iter().filter(|p| p.team != my_team).count();
            let distance = k.killer_pos.map(|kp| kp.dist(&k.victim_pos));
            let traded = kills.iter().any(|t| {
                t.round == k.round
                    && t.victim == k.killer
                    && t.killer_team == my_team
                    && t.time_ms >= k.time_ms
                    && t.time_ms - k.time_ms <= TRADE_WINDOW_MS
            });
            let my_loadout = loadout.get(&(k.round, me.to_string())).copied();
            let killer_loadout = loadout.get(&(k.round, k.killer.clone())).copied();
            let side = round.and_then(|r| r.attackers.as_ref()).map(|a| if *a == my_team { "attack" } else { "defense" });

            let mut tags = Vec::new();
            if k.first_of_round {
                tags.push("first_death");
            }
            tags.push(if traded { "traded" } else { "not_traded" });
            if k.killer_team != my_team {
                let nearest = allies.iter().map(|a| a.pos.dist(&k.victim_pos)).fold(f64::INFINITY, f64::min);
                if !allies.is_empty() && nearest > ISOLATED_UNITS {
                    tags.push("isolated");
                }
                if enemies > allies.len() + 1 {
                    tags.push("outnumbered");
                }
                if let (Some(view), Some(kp)) = (my_view, k.killer_pos)
                    && view_angle(&k.victim_pos, view, &kp) > FACING_AWAY_DEG
                {
                    tags.push("facing_away");
                }
                if let (Some(mine), Some(theirs)) = (my_loadout, killer_loadout)
                    && theirs - mine >= 1_500
                    && (mine as f64) < theirs as f64 * 0.6
                {
                    tags.push("gun_disadvantage");
                }
                if let Some(d) = distance {
                    if d > LONG_RANGE_UNITS {
                        tags.push("long_range");
                    } else if d < CLOSE_RANGE_UNITS {
                        tags.push("close_range");
                    }
                }
            }
            if round.and_then(|r| r.plant_time).is_some_and(|pt| pt <= k.time_ms) {
                tags.push("post_plant");
            }
            DeathInsight {
                round: k.round,
                time_ms: k.time_ms,
                killer: k.killer.clone(),
                killer_agent: agent_of.get(&k.killer).cloned().flatten(),
                weapon: k.weapon.clone(),
                damage_type: k.damage_type.clone(),
                ability: k.ability.clone(),
                my_pos: k.victim_pos,
                killer_pos: k.killer_pos,
                distance_m: distance.map(|d| d / 100.0),
                allies_alive: allies.len(),
                enemies_alive: enemies,
                my_loadout,
                killer_loadout,
                side,
                traded,
                tags,
            }
        })
        .collect();

    let teams = arr(details, "teams");
    let my_t = teams.iter().find(|t| s(t, "teamId").as_deref() == Some(my_team.as_str()));
    let rounds_won = my_t.map_or(0, |t| i(t, "roundsWon"));
    let rounds_lost = teams.iter().filter(|t| s(t, "teamId").as_deref() != Some(my_team.as_str())).map(|t| i(t, "roundsWon")).max().unwrap_or(0);
    let won = my_t.and_then(|t| t.get("won")).and_then(|w| w.as_bool()).unwrap_or(false);

    Some(MatchAnalysis {
        match_id: s(&info, "matchId").unwrap_or_default(),
        map_id: s(&info, "mapId"),
        queue_id: queue,
        started_at: i(&info, "gameStartMillis"),
        me: me.to_string(),
        my_team,
        result: if won { "win" } else if rounds_won == rounds_lost { "draw" } else { "loss" },
        rounds_won,
        rounds_lost,
        players: rows,
        rounds,
        kills,
        duels,
        my_deaths,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn kill(t: i64, killer: &str, victim: &str, vx: f64, positions: Value) -> Value {
        json!({"roundTime": t, "killer": killer, "victim": victim, "victimLocation": {"x": vx, "y": 0.0},
               "playerLocations": positions, "finishingDamage": {"damageType": "Weapon", "damageItem": "ABC"}})
    }

    #[test]
    fn duels_trades_and_tags() {
        // me (Blue) dies first to e1 while looking away and alone; ally trades within 2s.
        let details = json!({
            "matchInfo": {"matchId": "m", "queueID": "competitive", "mapId": "/Game/Maps/Ascent/Ascent"},
            "players": [
                {"subject": "me", "teamId": "Blue", "partyId": "p", "gameName": "Me", "tagLine": "1", "characterId": "A", "stats": {"kills": 1, "deaths": 1, "roundsPlayed": 2, "score": 400}},
                {"subject": "ally", "teamId": "Blue", "partyId": "q", "characterId": "B", "stats": {"roundsPlayed": 2}},
                {"subject": "e1", "teamId": "Red", "partyId": "r", "characterId": "C", "stats": {"roundsPlayed": 2}}
            ],
            "teams": [{"teamId": "Blue", "won": true, "roundsWon": 13}, {"teamId": "Red", "won": false, "roundsWon": 5}],
            "roundResults": [
                {"roundNum": 0, "winningTeam": "Blue", "playerStats": [
                    {"subject": "e1", "kills": [kill(10_000, "e1", "me", 0.0, json!([
                        {"subject": "me", "viewRadians": std::f64::consts::PI, "location": {"x": 0.0, "y": 0.0}},
                        {"subject": "e1", "viewRadians": std::f64::consts::PI, "location": {"x": 1000.0, "y": 0.0}},
                        {"subject": "ally", "viewRadians": 0.0, "location": {"x": -3000.0, "y": 0.0}}
                    ]))], "economy": {"loadoutValue": 4000}},
                    {"subject": "ally", "kills": [kill(12_000, "ally", "e1", 1000.0, json!([]))], "economy": {"loadoutValue": 3000}},
                    {"subject": "me", "damage": [{"receiver": "e1", "damage": 120, "headshots": 1, "bodyshots": 2, "legshots": 0}], "economy": {"loadoutValue": 1000}}
                ]},
                {"roundNum": 1, "winningTeam": "Blue", "playerStats": [
                    {"subject": "me", "kills": [kill(5_000, "me", "e1", 0.0, json!([]))]}
                ]}
            ]
        });
        let a = analyze(&details, "me").unwrap();
        assert_eq!(a.result, "win");
        let d = &a.duels[0];
        assert_eq!((d.enemy.as_str(), d.kills, d.deaths, d.opening_kills, d.opening_deaths), ("e1", 1, 1, 1, 1));
        assert_eq!(d.damage_dealt, 120);
        let death = &a.my_deaths[0];
        assert!(death.traded);
        for t in ["first_death", "traded", "isolated", "facing_away", "gun_disadvantage"] {
            assert!(death.tags.contains(&t), "missing {t}: {:?}", death.tags);
        }
        assert_eq!(death.distance_m, Some(10.0));
        // Only you and your party are named.
        assert!(a.players.iter().find(|p| p.puuid == "e1").unwrap().name.is_none());
        assert_eq!(a.players.iter().find(|p| p.is_me).unwrap().name.as_deref(), Some("Me#1"));
    }
}
