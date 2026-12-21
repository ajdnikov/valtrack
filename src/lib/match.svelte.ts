// Saved matches and the match selected for Duels / Map review / Why I died.
import { invoke } from "@tauri-apps/api/core";
import { assets } from "./assets.svelte";
import type { MatchAnalysis, SavedMatch } from "./types";

class MatchState {
  saved = $state<SavedMatch[]>([]);
  selectedId = $state<string | null>(null);
  analysis = $state<MatchAnalysis | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);
  private cache = new Map<string, MatchAnalysis>();

  async refresh() {
    try {
      this.saved = await invoke<SavedMatch[]>("list_saved_matches");
    } catch (e) {
      this.error = String(e);
      return;
    }
    const stillThere = this.saved.some((m) => m.match_id === this.selectedId);
    if (!stillThere) {
      this.selectedId = null;
      this.analysis = null;
    }
    // Default to the latest match that has a map with sides (skip deathmatch-style modes).
    if (!this.selectedId && this.saved.length) {
      const pick = this.saved.find((m) => !["deathmatch", "hurm", "ggteam"].includes(m.queue_id ?? "")) ?? this.saved[0];
      this.select(pick.match_id);
    }
  }

  async select(id: string) {
    this.selectedId = id;
    this.error = null;
    const cached = this.cache.get(id);
    if (cached) {
      this.analysis = cached;
      return;
    }
    this.loading = true;
    try {
      const a = await invoke<MatchAnalysis>("get_match_analysis", { matchId: id });
      this.cache.set(id, a);
      if (this.selectedId === id) this.analysis = a;
    } catch (e) {
      if (this.selectedId === id) {
        this.error = String(e);
        this.analysis = null;
      }
    } finally {
      if (this.selectedId === id) this.loading = false;
    }
  }
}

export const matchState = new MatchState();

/** How a player in a finished match is shown: you, your party by name, others by agent. */
export function playerLabel(a: MatchAnalysis | null, puuid: string) {
  const p = a?.players.find((x) => x.puuid === puuid);
  if (!p) return "Unknown";
  if (p.is_me) return "You";
  return p.name ?? assets.agent(p.agent_id)?.displayName ?? "Unknown";
}

export function matchLabel(m: SavedMatch) {
  const date = new Date(m.started_at).toLocaleString(undefined, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  const map = assets.map(m.map_id)?.displayName ?? "Unknown map";
  const agent = assets.agent(m.agent_id)?.displayName ?? "";
  return `${date} · ${map} · ${m.rounds_won}–${m.rounds_lost} ${m.result.toUpperCase()} · ${agent}`;
}
