# Valorant Tracker: Plan

A desktop app built with Rust and Tauri 2 that runs next to Valorant on your own PC.

## Data sources
| Source | What it gives | When |
|---|---|---|
| Local Riot Client (lockfile) | Tokens, game state, party and live score (from presence data) | Always |
| Live match / agent select endpoints | Roster: PUUIDs, agents, teams, levels, hidden-name flag | During the game |
| Rank data endpoint | Rank, RR, peak rank, win rate | During the game |
| **Match details endpoint** | Every kill: killer, victim, weapon, time, **positions and view angles of all 10 players at the moment of the kill**, damage (head/body/legs per opponent), economy, plants and defuses | **After the match** |
| valorant-api.com | Minimaps, agent and weapon icons, map coordinate transforms | Cached |

Limit: Riot gives **no live kill feed**. Kill, death and position details only exist after the match ends. During a match we only have the roster, ranks and round score.

## Tabs

### 1. Live
- Agent select: your team, with agents locked in as it happens
- In game: all 10 players with rank, peak rank, win rate, K/D, HS%, level and party markers; live round score from presence data
- Hidden players are shown as "Hidden (Agent)" and never unmasked

### 2. Duels (1v1s)
For a chosen match, a grid of **you vs. each enemy**:
- Kills you got on them vs. deaths to them, so you see who won the matchup
- Opening duels (first blood / first death) per round
- Damage dealt and taken per enemy, and your headshot rate against each
- Per-round list: "R7: You killed Reyna (Vandal, head)" / "R8: Died to Jett (Operator)"

### 3. Map review
- Minimap with markers for **where you died** (red) and **where you got kills** (green), with a line from killer to victim
- Filter by round, side (attack/defense), enemy or weapon
- **Round replay:** step through each kill in a round and see all 10 players' positions at that moment. These are snapshots, not continuous movement, because Riot only records positions when someone dies.
- Heatmap of your deaths **across all saved games** on the selected map

### 4. Death analysis ("Why I died")
Rule-based tags on each death, worked out from positions, view angles, timing and economy:
| Tag | How it's detected |
|---|---|
| Caught from behind | Your view angle pointed away from the killer |
| Isolated | No teammate within X meters |
| Not traded | No teammate killed your killer within ~3 s |
| Opening death | First death of the round |
| Gun disadvantage | Your loadout value was much lower than the killer's |
| Repeated spot | You've died at this spot many times on this map |
| Late-round death | Died after the plant / with time running out |

Plus **improvement tips** built from patterns across games, e.g. "On Ascent B-main you die isolated in 60% of defense rounds; play closer to your teammates or ask for a crossfire."
Optional later: an AI coach (Claude API) that writes a match summary from these stats. This needs an API key and costs a little per match.

### 5. History (every game saved on your PC)
- A background watcher detects when a match ends (game state goes from in game to menus), fetches the match details and **saves them automatically**
- On first start, it also fills in your recent matches from your match history
- Storage: SQLite plus the raw JSON in `%APPDATA%\ValorantTracker\`, so a stats feature added later can still use old games
- Match list with filters (map, agent, mode, win/loss); click a match to open it in the Duels, Map review or Death analysis tabs
- Long-term stats: per-agent, per-map and per-weapon results, and trends over time
- Optional: start and stop **OBS recording** automatically through OBS WebSocket, so every match also has a video saved next to its data

## Build order
1. Rust core: lockfile, tokens, region and shard detection, game-state polling (command-line test)
2. Live tab: roster plus ranks and stats, parties, rate limiting and cache
3. Match watcher, SQLite storage and the History tab
4. Duels tab
5. Map review: coordinate transforms, death/kill markers, round replay, heatmap
6. Death analysis tags and improvement tips
7. Polish: system tray, start with Windows, installer; optional OBS and AI coach

## Stack
Rust (tokio, reqwest, serde, sqlx/SQLite) + Tauri 2 + a web front end (Svelte or React) with a canvas for the maps.
