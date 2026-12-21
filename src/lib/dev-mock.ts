// Dev-only: when the page runs in a normal browser (not inside Tauri), answer the
// backend commands with sample data so the UI can be previewed without Valorant.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { DeathReport, KillEvent, LiveMatch, LivePlayer, MatchAnalysis, PlayerPos, Profile, SavedMatch, Status } from "./types";
import { assets } from "./assets.svelte";

const AGENTS = {
  jett: "add6443a-41bd-e414-f6ad-e58d267f4e95",
  omen: "8e253930-4c05-31dd-1b6c-968525494517",
  sova: "320b2a48-4d9b-a075-30f1-1f93a9b638fa",
  killjoy: "1e58de9c-4950-5125-93e9-a0aee9f98746",
  sage: "569fdd95-4d10-43ab-ca70-79becc718b46",
  reyna: "a3bfb853-43b2-7238-a4f1-ad90e9e46bcc",
  raze: "f94c3b30-42be-e959-889c-5aa313dba261",
  cypher: "117ed9e3-49f3-6512-3ccf-0cada7e3823b",
  brimstone: "9f0d8ba9-4140-b941-57d3-a7ad57c6b417",
  phoenix: "eb93336a-449b-9c1b-0a54-a891f7921d69",
};

let n = 0;
function player(agent: string, ally: boolean, o: Partial<LivePlayer> = {}): LivePlayer {
  n++;
  const tier = 15 + ((n * 7) % 10);
  return {
    puuid: `p${n}`,
    team_id: ally ? "Blue" : "Red",
    is_me: false,
    is_ally: ally,
    agent_id: agent,
    agent_locked: true,
    hidden: false,
    game_name: `Player${n}`,
    tag_line: "TEST",
    level: 40 + n * 23,
    party: null,
    rank: { tier, rr: (n * 37) % 100, wins: 10 + n, games: 20 + n * 2, peak_tier: Math.min(27, tier + 2), peak_act: "E8 A2" },
    rank_failed: false,
    stats: { matches: 5, wins: 3, kills: 80 + n * 3, deaths: 75, assists: 20, kd: 0.8 + n * 0.06, hs_pct: 15 + n, acs: 180 + n * 9 },
    stats_loading: false,
    ...o,
  };
}

const status: Status = {
  phase: "InGame",
  me: { puuid: "p1", game_name: "Player1", tag_line: "TEST" },
  region: { region: "eu", shard: "eu" },
  client_version: "dev",
  match_id: "mock",
  map: "/Game/Maps/Ascent/Ascent",
  queue_id: "competitive",
  party_id: null,
  score_ally: 7,
  score_enemy: 5,
  error: null,
};

const live: LiveMatch = {
  match_id: "mock",
  source: "InGame",
  map_id: "/Game/Maps/Ascent/Ascent",
  queue_id: "competitive",
  ended: false,
  players: [
    player(AGENTS.jett, true, { is_me: true, party: 1 }),
    player(AGENTS.omen, true, { party: 1 }),
    player(AGENTS.sova, true, { hidden: true, game_name: null, tag_line: null }),
    player(AGENTS.killjoy, true, { rank: null, stats: null, stats_loading: true }),
    player(AGENTS.sage, true, { stats: null }),
    player(AGENTS.reyna, false, { party: 2 }),
    player(AGENTS.raze, false, { party: 2 }),
    player(AGENTS.cypher, false, { hidden: true, game_name: null, tag_line: null, level: null }),
    player(AGENTS.brimstone, false),
    player(AGENTS.phoenix, false, { rank: { tier: 0, rr: 0, wins: 0, games: 0, peak_tier: 0, peak_act: null } }),
  ],
};

const profile: Profile = {
  puuid: "p1",
  game_name: "Player1",
  tag_line: "TEST",
  is_me: true,
  account_level: 116,
  player_card: "9fb348bc-41a0-91ad-8a3e-818035c4e561",
  rank: { tier: 18, rr: 65, wins: 55, games: 104, peak_tier: 18, peak_act: "V26 A6" },
  summary: { matches: 10, wins: 7, kills: 153, deaths: 131, assists: 41, kd: 1.17, hs_pct: 24, acs: 219 },
  agents: [
    { agent_id: AGENTS.jett, matches: 8, wins: 6, kd: 1.21, acs: 228 },
    { agent_id: AGENTS.omen, matches: 2, wins: 1, kd: 0.98, acs: 186 },
  ],
  matches: [
    ["win", 13, 10, 23, 17, 8, 286, 15, "/Game/Maps/Ascent/Ascent"],
    ["loss", 2, 13, 9, 11, 1, 159, -21, "/Game/Maps/Bonsai/Bonsai"],
    ["draw", 15, 15, 17, 18, 6, 179, 0, "/Game/Maps/Ascent/Ascent"],
    ["win", 13, 7, 15, 12, 3, 211, 16, "/Game/Maps/Bonsai/Bonsai"],
  ].map(([result, rw, rl, k, d, a, acs, rr, map], i) => ({
    match_id: `m${i}`, started_at: Date.now() - (i + 1) * 5_400_000, map_id: map as string, queue_id: "competitive",
    agent_id: AGENTS.jett, result: result as "win", rounds_won: rw as number, rounds_lost: rl as number,
    kills: k as number, deaths: d as number, assists: a as number, acs: acs as number, hs_pct: 24, rr_change: rr as number, tier_after: 18,
  })),
  acts: [
    { label: "V26 A6", start: "6", tier: 18, peak_tier: 18, wins: 55, games: 104 },
    { label: "V26 A5", start: "5", tier: 16, peak_tier: 17, wins: 60, games: 129 },
  ],
};

const MAPS = ["/Game/Maps/Ascent/Ascent", "/Game/Maps/Bonsai/Bonsai", "/Game/Maps/Triad/Triad", "/Game/Maps/Duality/Duality"];
const saved: SavedMatch[] = Array.from({ length: 14 }, (_, i) => {
  const win = (i * 5) % 3 !== 0;
  const k = 10 + ((i * 7) % 15);
  const d = 9 + ((i * 5) % 10);
  return {
    match_id: `s${i}`,
    started_at: Date.now() - i * 4_000_000 - Math.floor(i / 4) * 86_400_000,
    map_id: MAPS[i % 4],
    queue_id: i % 5 === 4 ? "unrated" : "competitive",
    agent_id: [AGENTS.jett, AGENTS.omen, AGENTS.jett, AGENTS.sova][i % 4],
    result: win ? "win" : "loss",
    rounds_won: win ? 13 : 4 + (i % 8),
    rounds_lost: win ? 4 + (i % 8) : 13,
    kills: k, deaths: d, assists: i % 7, score: k * 230, rounds: 20,
    headshots: 10 + i, bodyshots: 30, legshots: 3,
    party_size: i % 3 === 0 ? 2 : 1,
    rr_change: i % 5 === 4 ? null : win ? 16 : -18,
    tier_after: 18,
  };
});

// Map-normalised (0..1) → game coordinates, so sample points land on the minimap.
function game(mapUrl: string, u: number, v: number) {
  const m = assets.map(mapUrl);
  if (!m) return { x: 0, y: 0 };
  return { x: (v - m.yScalarToAdd) / m.yMultiplier, y: (u - m.xScalarToAdd) / m.xMultiplier };
}

function mockAnalysis(): MatchAnalysis {
  const map = "/Game/Maps/Ascent/Ascent";
  const ids = ["me", "a1", "a2", "a3", "a4", "e1", "e2", "e3", "e4", "e5"];
  const ag = [AGENTS.jett, AGENTS.omen, AGENTS.sova, AGENTS.killjoy, AGENTS.sage, AGENTS.reyna, AGENTS.raze, AGENTS.cypher, AGENTS.brimstone, AGENTS.phoenix];
  const team = (p: string) => (p === "me" || p.startsWith("a") ? "Blue" : "Red");
  const rnd = (i: number) => ((Math.sin(i * 12.9898) * 43758.5453) % 1 + 1) % 1;
  const kills: KillEvent[] = [];
  let seed = 1;
  for (let r = 0; r < 8; r++) {
    for (let k = 0; k < 5; k++) {
      const killer = ids[Math.floor(rnd(seed++) * 10)];
      const enemies = ids.filter((x) => team(x) !== team(killer));
      const victim = enemies[Math.floor(rnd(seed++) * enemies.length)];
      const positions: PlayerPos[] = ids.map((p, i) => ({
        puuid: p, team: team(p),
        pos: game(map, 0.25 + rnd(seed + i) * 0.5, 0.2 + rnd(seed + i + 50) * 0.6),
        view: rnd(seed + i + 99) * 6.28,
      }));
      seed += 20;
      kills.push({
        round: r, time_ms: 15000 + k * 9000, killer, victim, killer_team: team(killer), victim_team: team(victim),
        weapon: "9c82e19d-4575-0200-1a81-3eacf00cf872", damage_type: "Weapon", ability: null,
        victim_pos: positions.find((p) => p.puuid === victim)!.pos, killer_pos: positions.find((p) => p.puuid === killer)!.pos,
        positions, assistants: [], first_of_round: k === 0,
      });
    }
  }
  const players = ids.map((p, i) => ({
    puuid: p, team: team(p), agent_id: ag[i], name: p === "me" ? "Player1#TEST" : p === "a1" ? "Duo#TEST" : null,
    is_me: p === "me", in_my_party: p === "me" || p === "a1",
    kills: kills.filter((k) => k.killer === p).length, deaths: kills.filter((k) => k.victim === p).length, assists: i % 4,
    acs: 150 + rnd(i) * 150, hs_pct: 15 + rnd(i + 3) * 20, damage: 1000 + i * 120,
    first_kills: kills.filter((k) => k.first_of_round && k.killer === p).length, first_deaths: kills.filter((k) => k.first_of_round && k.victim === p).length,
  }));
  const duels = ids.slice(5).map((e, i) => {
    const ev = kills.filter((k) => (k.killer === "me" && k.victim === e) || (k.killer === e && k.victim === "me"));
    return {
      enemy: e, agent_id: ag[5 + i], kills: ev.filter((k) => k.killer === "me").length, deaths: ev.filter((k) => k.victim === "me").length,
      damage_dealt: 200 + i * 60, damage_taken: 150 + i * 70, headshots: 3 + i, hits: 20, opening_kills: ev.filter((k) => k.killer === "me" && k.first_of_round).length,
      opening_deaths: ev.filter((k) => k.victim === "me" && k.first_of_round).length,
      events: ev.map((k) => ({ round: k.round, time_ms: k.time_ms, won: k.killer === "me", weapon: k.weapon, damage_type: "Weapon", opening: k.first_of_round })),
    };
  });
  const tagSets: MatchAnalysis["my_deaths"][number]["tags"][] = [["first_death", "not_traded", "isolated"], ["traded", "outnumbered"], ["not_traded", "facing_away", "long_range"], ["not_traded", "gun_disadvantage", "post_plant"]];
  return {
    match_id: "s0", map_id: map, queue_id: "competitive", started_at: Date.now() - 3_600_000, me: "me", my_team: "Blue",
    result: "win", rounds_won: 13, rounds_lost: 9, players, kills, duels,
    rounds: Array.from({ length: 8 }, (_, r) => ({ num: r, winning_team: r % 3 ? "Blue" : "Red", result: r % 2 ? "Eliminated" : "Bomb detonated", attackers: r < 12 ? "Red" : "Blue", plant_time: r % 2 ? null : 40000, plant_site: r % 2 ? null : "A", plant_pos: r % 2 ? null : game(map, 0.62, 0.32), defuse_time: null, my_loadout: 3900, my_weapon: null })),
    my_deaths: kills.filter((k) => k.victim === "me").map((k, i) => ({
      round: k.round, time_ms: k.time_ms, killer: k.killer, killer_agent: ag[ids.indexOf(k.killer)], weapon: k.weapon, damage_type: "Weapon", ability: null,
      my_pos: k.victim_pos, killer_pos: k.killer_pos, distance_m: 8 + i * 6, allies_alive: 3, enemies_alive: 4, my_loadout: 2400, killer_loadout: 4700,
      side: "defense" as const, traded: i % 4 === 1, tags: tagSets[i % 4],
    })),
  };
}

/** The sample analysis, with its players renamed to the live roster's PUUIDs. */
function liveAnalysis(): MatchAnalysis {
  const a = mockAnalysis();
  const ids: Record<string, string> = { me: "p1", a1: "p2", a2: "p3", a3: "p4", a4: "p5", e1: "p6", e2: "p7", e3: "p8", e4: "p9", e5: "p10" };
  return {
    ...a,
    match_id: "mock",
    me: "p1",
    players: a.players.map((p) => ({ ...p, puuid: ids[p.puuid] })),
    duels: a.duels.map((d) => ({ ...d, enemy: ids[d.enemy] })),
  };
}

function mockReport(): DeathReport {
  const a = mockAnalysis();
  return {
    matches: 12, rounds: 260,
    deaths: Array.from({ length: 6 }, () => a.my_deaths).flat().map((d) => ({ match_id: "s0", started_at: 0, round: d.round, side: d.side, pos: d.my_pos, killer_pos: d.killer_pos, killer_agent: d.killer_agent, weapon: d.weapon, damage_type: d.damage_type, tags: d.tags })),
    kills: a.kills.filter((k) => k.killer === "me").map((k) => ({ match_id: "s0", round: k.round, side: "attack" as const, pos: k.victim_pos, my_pos: k.killer_pos })),
    tag_counts: { first_death: 34, not_traded: 98, traded: 52, isolated: 41, outnumbered: 60, facing_away: 22, gun_disadvantage: 17, post_plant: 30, long_range: 25, close_range: 38 },
    opening_duels: [21, 34],
  };
}

export function installMock() {
  const params = new URLSearchParams(location.search);
  mockWindows(params.get("view") === "live" ? "live" : "main");
  // ?final=1 previews the live window after the match ended and was saved.
  const final = params.has("final");
  if (final) {
    live.ended = true;
    status.phase = "Menus";
  }
  mockIPC((cmd) => {
    if (cmd === "get_status") return status;
    if (cmd === "get_live") return live;
    if (cmd === "preview_last_match") return null;
    if (cmd === "get_profile") return profile;
    if (cmd === "list_saved_matches") return saved;
    if (cmd === "get_match_analysis") return final ? liveAnalysis() : mockAnalysis();
    if (cmd === "get_head_to_head")
      return [
        { enemy: "p6", matches: 3, kills: 9, deaths: 5, headshots: 7, hits: 31, last_played: Date.now() - 2 * 86_400_000 },
        { enemy: "p8", matches: 1, kills: 1, deaths: 3, headshots: 0, hits: 9, last_played: Date.now() - 20 * 86_400_000 },
      ];
    if (cmd === "show_live_window") return null;
    if (cmd === "get_death_report") return mockReport();
    if (cmd === "get_settings")
      return { settings: { data_dir: null, start_minimized: true, close_to_tray: true, live_window: true }, autostart: true, data_dir: "C:/Users/you/AppData/Roaming/ValorantTracker", default_data_dir: "C:/Users/you/AppData/Roaming/ValorantTracker" };
    if (cmd === "get_save_status")
      return { saved: saved.length, syncing: false, progress: null, waiting_for_match: false, last_saved_at: null, error: null, data_dir: "C:/dev" };
    if (cmd.startsWith("plugin:event|")) return 0;
  });
}
