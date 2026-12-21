<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { assets, queueName, titleCase } from "./assets.svelte";
  import type { LiveMatch, LivePlayer, Status } from "./types";

  let {
    status,
    live,
    onopenprofile,
  }: { status: Status | null; live: LiveMatch | null; onopenprofile: (puuid: string) => void } = $props();

  let previewError = $state<string | null>(null);
  let previewLoading = $state(false);

  const PARTY_COLORS = ["#f5c542", "#4fd1a5", "#b388ff", "#64b5f6", "#ff8a65"];
  const partyColor = (n: number | null) => (n ? PARTY_COLORS[(n - 1) % PARTY_COLORS.length] : "transparent");

  let allies = $derived(live?.players.filter((p) => p.is_ally) ?? []);
  let enemies = $derived(live?.players.filter((p) => !p.is_ally) ?? []);
  let map = $derived(assets.map(live?.map_id ?? null));
  let loaded = $derived(live ? live.players.filter((p) => !p.stats_loading).length : 0);
  let canPreview = $derived(status?.phase === "Menus");
  let showScore = $derived(live?.source === "InGame" && !live.ended && status?.score_ally != null);

  let badge = $derived.by(() => {
    if (!live) return null;
    if (live.source === "Preview") return { text: "Last match", cls: "preview" };
    if (live.ended) return { text: "Ended", cls: "ended" };
    return live.source === "Pregame" ? { text: "Agent select", cls: "pregame" } : { text: "Live", cls: "live" };
  });

  async function preview() {
    previewError = null;
    previewLoading = true;
    try {
      await invoke("preview_last_match");
    } catch (e) {
      previewError = String(e);
    } finally {
      previewLoading = false;
    }
  }

  const fmt = (v: number | null | undefined, digits = 0) => (v == null ? "—" : v.toFixed(digits));
  const kdClass = (kd: number) => (kd >= 1.2 ? "good" : kd < 0.9 ? "bad" : "");
  const winRate = (p: LivePlayer) => (p.rank && p.rank.games > 0 ? (p.rank.wins * 100) / p.rank.games : null);
</script>

{#snippet rankCell(tier: number, sub: string | null)}
  {const t = $derived(assets.tier(tier))}
  <div class="rank">
    {#if t?.smallIcon && tier > 0}<img src={t.smallIcon} alt="" />{/if}
    <div>
      <div class="rank-name" style:color={tier > 0 ? assets.tierColor(tier) : undefined}>
        {tier > 0 ? titleCase(t?.tierName ?? `Tier ${tier}`) : "Unranked"}
      </div>
      {#if sub}<div class="sub">{sub}</div>{/if}
    </div>
  </div>
{/snippet}

{#snippet skeleton(width = 48)}
  <span class="skeleton" style:width="{width}px"></span>
{/snippet}

{#snippet team(title: string, players: LivePlayer[], side: "ally" | "enemy")}
  <section class="team {side}">
    <h2>{title}</h2>
    <table>
      <thead>
        <tr>
          <th class="party-col"></th>
          <th>Agent</th>
          <th>Player</th>
          <th>Rank</th>
          <th>Peak</th>
          <th class="num" title="Win rate this act">Act WR</th>
          <th class="num" title="Last 5 competitive matches">K/D</th>
          <th class="num">HS%</th>
          <th class="num">ACS</th>
          <th class="num">Lvl</th>
        </tr>
      </thead>
      <tbody>
        {#each players as p (p.puuid)}
          {const agent = $derived(assets.agent(p.agent_id))}
          <tr class={{ me: p.is_me }}>
            <td class="party-col">
              <span class="party" style:background={partyColor(p.party)} title={p.party ? `Party ${p.party}` : "Solo"}></span>
            </td>
            <td>
              <div class={["agent", { unlocked: !p.agent_locked }]}>
                {#if agent}
                  <img src={agent.displayIconSmall} alt="" />
                  <span>{agent.displayName}</span>
                {:else}
                  <span class="placeholder-icon"></span>
                  <span class="muted">{p.agent_id ? "…" : "Picking"}</span>
                {/if}
              </div>
            </td>
            <td class="player">
              {#if p.hidden}
                <span class="hidden-name" title="This player hides their name, so their profile is private">Hidden</span>
              {:else if p.game_name}
                <button class="player-link" onclick={() => onopenprofile(p.puuid)} title="Open profile">
                  <span class="name">{p.game_name}</span><span class="tag">#{p.tag_line}</span>
                </button>
              {:else}
                <span class="muted">—</span>
              {/if}
              {#if p.is_me}<span class="you">You</span>{/if}
            </td>
            <td>
              {#if p.rank}
                {@render rankCell(p.rank.tier, p.rank.tier > 0 ? `${p.rank.rr} RR` : null)}
              {:else if p.rank_failed}
                <span class="muted">—</span>
              {:else}
                {@render skeleton(90)}
              {/if}
            </td>
            <td>
              {#if p.rank}
                {@render rankCell(p.rank.peak_tier, p.rank.peak_act)}
              {:else if !p.rank_failed}
                {@render skeleton(90)}
              {/if}
            </td>
            <td class="num">
              {#if p.rank}
                {const wr = $derived(winRate(p))}
                {#if wr != null}
                  <div>{fmt(wr)}%</div>
                  <div class="sub">{p.rank.wins}W / {p.rank.games - p.rank.wins}L</div>
                {:else}<span class="muted">—</span>{/if}
              {:else if !p.rank_failed}{@render skeleton(36)}{/if}
            </td>
            {#if p.stats_loading}
              <td class="num">{@render skeleton(32)}</td>
              <td class="num">{@render skeleton(32)}</td>
              <td class="num">{@render skeleton(32)}</td>
            {:else if p.stats}
              <td class="num {kdClass(p.stats.kd)}" title="{p.stats.kills}/{p.stats.deaths}/{p.stats.assists} over {p.stats.matches} matches">
                {fmt(p.stats.kd, 2)}
              </td>
              <td class="num">{p.stats.hs_pct == null ? "—" : `${fmt(p.stats.hs_pct)}%`}</td>
              <td class="num">{fmt(p.stats.acs)}</td>
            {:else}
              <td class="num muted" colspan="3" title="No recent competitive matches">no recent comp</td>
            {/if}
            <td class="num muted">{p.level ?? "—"}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>
{/snippet}

{#if live}
  <header class="banner" style:background-image={map ? `url(${map.splash})` : undefined}>
    <div class="banner-inner">
      <div>
        <div class="map-name">{map?.displayName ?? "Unknown map"}</div>
        <div class="meta">
          {queueName(live.queue_id)}
          {#if loaded < live.players.length}
            <span class="loading-note">· loading stats {loaded}/{live.players.length}</span>
          {/if}
        </div>
      </div>
      <div class="banner-right">
        {#if showScore}
          <div class="score"><span class="ally-score">{status?.score_ally}</span> – <span class="enemy-score">{status?.score_enemy}</span></div>
        {/if}
        {#if badge}<span class="badge {badge.cls}">{badge.text}</span>{/if}
        <button class="open-window" onclick={() => invoke("show_live_window")} title="Scoreboard and you-vs-enemies in its own window">Open live window</button>
      </div>
    </div>
  </header>

  {@render team("Your team", allies, "ally")}
  {#if live.source === "Pregame"}
    <section class="team enemy">
      <h2>Enemy team</h2>
      <p class="muted pad">Riot reveals the enemy team when the match loads.</p>
    </section>
  {:else}
    {@render team("Enemy team", enemies, "enemy")}
  {/if}

  {#if live.source === "Preview" || live.ended}
    <p class="footnote">
      {#if live.source === "Preview"}Preview of your last match. Names of players outside your party are hidden, because finished matches don't say who chose to hide their name.{/if}
      {#if canPreview}<button class="link" onclick={preview} disabled={previewLoading}>Reload last match</button>{/if}
    </p>
  {/if}
{:else}
  <div class="empty">
    <h2>No match right now</h2>
    <p class="muted">
      {#if status?.phase === "ClientClosed"}Start the Riot Client and Valorant.
      {:else if status?.phase === "ClientOnly"}Start Valorant.
      {:else}Live data appears automatically when you enter agent select.{/if}
    </p>
    {#if canPreview}
      <button onclick={preview} disabled={previewLoading}>{previewLoading ? "Loading…" : "Preview with my last match"}</button>
    {/if}
    {#if previewError}<p class="error">{previewError}</p>{/if}
  </div>
{/if}

<style>
  .banner {
    background-color: #1f2731;
    background-size: cover;
    background-position: center 40%;
    border-radius: 8px;
    overflow: hidden;
    margin-bottom: 16px;
  }
  .banner-inner {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 18px 20px;
    background: linear-gradient(90deg, rgba(15, 25, 35, 0.95) 30%, rgba(15, 25, 35, 0.6));
  }
  .map-name { font-size: 24px; font-weight: 700; letter-spacing: 0.5px; text-transform: uppercase; }
  .meta { color: #a8b3ad; margin-top: 2px; }
  .loading-note { color: #f5c542; }
  .banner-right { display: flex; align-items: center; gap: 16px; }
  .score { font-size: 26px; font-weight: 700; font-variant-numeric: tabular-nums; }
  .ally-score { color: #4fd1a5; }
  .enemy-score { color: #ff4655; }
  .badge { padding: 4px 10px; border-radius: 4px; font-size: 12px; font-weight: 600; text-transform: uppercase; letter-spacing: 0.5px; }
  .badge.live { background: #ff4655; color: #fff; }
  .badge.pregame { background: #f5c542; color: #0f1923; }
  .badge.ended, .badge.preview { background: #364150; color: #ece8e1; }

  .team { background: #1a222c; border-radius: 8px; margin-bottom: 16px; overflow: hidden; }
  .team h2 { margin: 0; padding: 10px 16px; font-size: 13px; text-transform: uppercase; letter-spacing: 1px; }
  .team.ally h2 { color: #4fd1a5; border-bottom: 2px solid #4fd1a5; }
  .team.enemy h2 { color: #ff4655; border-bottom: 2px solid #ff4655; }

  table { width: 100%; border-collapse: collapse; }
  th { text-align: left; font-size: 11px; color: #7c8a83; font-weight: 600; text-transform: uppercase; padding: 8px 10px; }
  td { padding: 6px 10px; border-top: 1px solid #252f3b; vertical-align: middle; }
  tr.me td { background: rgba(245, 197, 66, 0.06); }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .good { color: #4fd1a5; }
  .bad { color: #ff6b76; }

  .party-col { width: 4px; padding: 0 0 0 8px; }
  .party { display: block; width: 4px; height: 32px; border-radius: 2px; }

  .agent { display: flex; align-items: center; gap: 8px; min-width: 110px; }
  .agent img, .placeholder-icon { width: 32px; height: 32px; border-radius: 4px; background: #252f3b; display: inline-block; }
  .agent.unlocked { opacity: 0.5; }

  .player { white-space: nowrap; }
  .name { font-weight: 600; }
  .player-link { background: none; border: none; padding: 0; margin: 0; font: inherit; color: inherit; cursor: pointer; }
  .player-link:hover .name { color: #ff4655; text-decoration: underline; }
  .tag { color: #7c8a83; margin-left: 2px; }
  .hidden-name { font-style: italic; color: #7c8a83; }
  .you { margin-left: 8px; font-size: 10px; font-weight: 700; background: #f5c542; color: #0f1923; padding: 1px 5px; border-radius: 3px; text-transform: uppercase; }

  .rank { display: flex; align-items: center; gap: 8px; white-space: nowrap; }
  .rank img { width: 28px; height: 28px; }
  .rank-name { font-weight: 600; }
  .sub { font-size: 11px; color: #7c8a83; }
  .muted { color: #7c8a83; }
  .pad { padding: 12px 16px; margin: 0; }

  .skeleton {
    display: inline-block;
    height: 12px;
    border-radius: 3px;
    background: linear-gradient(90deg, #252f3b 25%, #303c4a 50%, #252f3b 75%);
    background-size: 200% 100%;
    animation: shimmer 1.2s infinite;
  }
  @keyframes shimmer { to { background-position: -200% 0; } }

  .empty { text-align: center; padding: 80px 20px; }
  .empty h2 { margin: 0 0 8px; }
  button {
    margin-top: 16px;
    background: #ff4655;
    color: #fff;
    border: none;
    padding: 10px 18px;
    border-radius: 4px;
    font-weight: 600;
    cursor: pointer;
  }
  button:disabled { opacity: 0.6; cursor: default; }
  button.link { background: none; color: #a8b3ad; text-decoration: underline; padding: 0; margin: 0 0 0 8px; font-weight: 400; }
  .footnote { color: #7c8a83; font-size: 12px; }
  .open-window { margin: 0; background: rgba(15, 25, 35, 0.7); color: #ece8e1; border: 1px solid #364150; padding: 5px 12px; font-size: 12px; font-weight: 600; }
  .error { color: #ff4655; }
</style>
