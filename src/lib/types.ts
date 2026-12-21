// Mirrors the Rust types in src-tauri/src/riot/.

export type Phase = "ClientClosed" | "ClientOnly" | "Menus" | "Pregame" | "InGame" | "Unknown";

export type Status = {
  phase: Phase;
  me: { puuid: string; game_name: string; tag_line: string } | null;
  region: { region: string; shard: string } | null;
  client_version: string | null;
  match_id: string | null;
  map: string | null;
  queue_id: string | null;
  party_id: string | null;
  score_ally: number | null;
  score_enemy: number | null;
  error: string | null;
};

export type RankInfo = {
  tier: number;
  rr: number;
  wins: number;
  games: number;
  peak_tier: number;
  peak_act: string | null;
};

export type RecentStats = {
  matches: number;
  wins: number;
  kills: number;
  deaths: number;
  assists: number;
  kd: number;
  hs_pct: number | null;
  acs: number | null;
};

export type LivePlayer = {
  puuid: string;
  team_id: string;
  is_me: boolean;
  is_ally: boolean;
  agent_id: string | null;
  agent_locked: boolean;
  hidden: boolean;
  game_name: string | null;
  tag_line: string | null;
  level: number | null;
  party: number | null;
  rank: RankInfo | null;
  rank_failed: boolean;
  stats: RecentStats | null;
  stats_loading: boolean;
};

export type LiveMatch = {
  match_id: string;
  source: "Pregame" | "InGame" | "Preview";
  map_id: string | null;
  queue_id: string | null;
  players: LivePlayer[];
  ended: boolean;
};

export type ProfileMatch = {
  match_id: string;
  started_at: number;
  map_id: string | null;
  queue_id: string | null;
  agent_id: string | null;
  result: "win" | "loss" | "draw";
  rounds_won: number;
  rounds_lost: number;
  kills: number;
  deaths: number;
  assists: number;
  acs: number | null;
  hs_pct: number | null;
  rr_change: number | null;
  tier_after: number | null;
};

export type AgentSummary = { agent_id: string; matches: number; wins: number; kd: number; acs: number | null };

export type ActRank = { label: string | null; start: string; tier: number; peak_tier: number; wins: number; games: number };

export type Profile = {
  puuid: string;
  game_name: string;
  tag_line: string;
  is_me: boolean;
  account_level: number | null;
  player_card: string | null;
  rank: RankInfo;
  acts: ActRank[];
  summary: RecentStats | null;
  agents: AgentSummary[];
  matches: ProfileMatch[];
};

export type SavedMatch = {
  match_id: string;
  started_at: number;
  map_id: string | null;
  queue_id: string | null;
  agent_id: string | null;
  result: "win" | "loss" | "draw";
  rounds_won: number;
  rounds_lost: number;
  kills: number;
  deaths: number;
  assists: number;
  score: number;
  rounds: number;
  headshots: number;
  bodyshots: number;
  legshots: number;
  party_size: number;
  rr_change: number | null;
  tier_after: number | null;
};

export type SaveStatus = {
  saved: number;
  syncing: boolean;
  progress: [number, number] | null;
  waiting_for_match: boolean;
  last_saved_at: number | null;
  error: string | null;
  data_dir: string;
};

export type Pos = { x: number; y: number };
export type PlayerPos = { puuid: string; team: string; pos: Pos; view: number };
export type KillEvent = {
  round: number; time_ms: number; killer: string; victim: string; killer_team: string; victim_team: string;
  weapon: string | null; damage_type: string; ability: string | null; victim_pos: Pos; killer_pos: Pos | null;
  positions: PlayerPos[]; assistants: string[]; first_of_round: boolean;
};
export type RoundInfo = {
  num: number; winning_team: string; result: string; attackers: string | null; plant_time: number | null;
  plant_site: string | null; plant_pos: Pos | null; defuse_time: number | null; my_loadout: number | null; my_weapon: string | null;
};
export type PlayerRow = {
  puuid: string; team: string; agent_id: string | null; name: string | null; is_me: boolean; in_my_party: boolean;
  kills: number; deaths: number; assists: number; acs: number | null; hs_pct: number | null; damage: number;
  first_kills: number; first_deaths: number;
};
export type DuelEvent = { round: number; time_ms: number; won: boolean; weapon: string | null; damage_type: string; opening: boolean };
export type Duel = {
  enemy: string; agent_id: string | null; kills: number; deaths: number; damage_dealt: number; damage_taken: number;
  headshots: number; hits: number; opening_kills: number; opening_deaths: number; events: DuelEvent[];
};
export type DeathTag =
  | "first_death" | "not_traded" | "traded" | "isolated" | "outnumbered" | "facing_away"
  | "gun_disadvantage" | "post_plant" | "long_range" | "close_range";
export type DeathInsight = {
  round: number; time_ms: number; killer: string; killer_agent: string | null; weapon: string | null; damage_type: string;
  ability: string | null; my_pos: Pos; killer_pos: Pos | null; distance_m: number | null; allies_alive: number;
  enemies_alive: number; my_loadout: number | null; killer_loadout: number | null; side: "attack" | "defense" | null;
  traded: boolean; tags: DeathTag[];
};
export type MatchAnalysis = {
  match_id: string; map_id: string | null; queue_id: string | null; started_at: number; me: string; my_team: string;
  result: "win" | "loss" | "draw"; rounds_won: number; rounds_lost: number; players: PlayerRow[]; rounds: RoundInfo[];
  kills: KillEvent[]; duels: Duel[]; my_deaths: DeathInsight[];
};
export type DeathPoint = {
  match_id: string; started_at: number; round: number; side: "attack" | "defense" | null; pos: Pos; killer_pos: Pos | null;
  killer_agent: string | null; weapon: string | null; damage_type: string; tags: DeathTag[];
};
export type KillPoint = { match_id: string; round: number; side: "attack" | "defense" | null; pos: Pos; my_pos: Pos | null };
export type DeathReport = {
  matches: number; rounds: number; deaths: DeathPoint[]; kills: KillPoint[];
  tag_counts: Partial<Record<DeathTag, number>>; opening_duels: [number, number];
};
export type HeadToHead = {
  enemy: string; matches: number; kills: number; deaths: number; headshots: number; hits: number; last_played: number;
};
export type SettingsView = {
  settings: { data_dir: string | null; start_minimized: boolean; close_to_tray: boolean; live_window: boolean };
  autostart: boolean;
  data_dir: string;
  default_data_dir: string;
};
