<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { assets, titleCase } from "./assets.svelte";
  import type { Profile } from "./types";

  let { puuid, onclose }: { puuid: string; onclose: () => void } = $props();

  let profile = $state<Profile | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    const id = puuid;
    profile = null;
    error = null;
    invoke<Profile>("get_profile", { puuid: id })
      .then((p) => { if (id === puuid) profile = p; })
      .catch((e) => { if (id === puuid) error = String(e); });
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }

  function openTracker() {
    if (!profile) return;
    const riotId = encodeURIComponent(`${profile.game_name}#${profile.tag_line}`);
    openUrl(`https://tracker.gg/valorant/profile/riot/${riotId}/overview`).catch(() => {});
  }

  const fmt = (v: number | null | undefined, d = 0) => (v == null ? "—" : v.toFixed(d));
  const tierName = (t: number) => (t > 0 ? titleCase(assets.tier(t)?.tierName ?? `Tier ${t}`) : "Unranked");
  const pct = (a: number, b: number) => (b > 0 ? `${Math.round((a * 100) / b)}%` : "—");

  function ago(ms: number) {
    if (!ms) return "";
    const h = (Date.now() - ms) / 3_600_000;
    if (h < 1) return `${Math.max(1, Math.round(h * 60))}m ago`;
    if (h < 24) return `${Math.round(h)}h ago`;
    return `${Math.round(h / 24)}d ago`;
  }
</script>

<svelte:window {onkeydown} />

{#snippet rankBadge(tier: number, sub: string | null, big = false)}
  {const t = $derived(assets.tier(tier))}
  <div class={["rank", { big }]}>
    {#if t?.smallIcon && tier > 0}<img src={t.smallIcon} alt="" />{/if}
    <div>
      <div class="rank-name" style:color={tier > 0 ? assets.tierColor(tier) : undefined}>{tierName(tier)}</div>
      {#if sub}<div class="sub">{sub}</div>{/if}
    </div>
  </div>
{/snippet}

<div class="backdrop" onclick={onclose} role="presentation"></div>
<aside class="panel" aria-label="Player profile">
  <header
    class="hero"
    style:background-image={profile?.player_card ? `url(https://media.valorant-api.com/playercards/${profile.player_card}/wideart.png)` : undefined}
  >
    <div class="hero-inner">
      <div>
        {#if profile}
          <div class="riot-id">
            <span class="name">{profile.game_name}</span><span class="tag">#{profile.tag_line}</span>
            {#if profile.is_me}<span class="you">You</span>{/if}
          </div>
          <div class="sub">Level {profile.account_level ?? "—"}</div>
        {:else}
          <div class="riot-id"><span class="name">Loading profile…</span></div>
        {/if}
      </div>
      <div class="hero-actions">
        {#if profile}<button class="ghost" onclick={openTracker}>Open on tracker.gg ↗</button>{/if}
        <button class="close" onclick={onclose} aria-label="Close">✕</button>
      </div>
    </div>
  </header>

  <div class="body">
    {#if error}
      <p class="error">{error}</p>
    {:else if !profile}
      <div class="loading"><span class="spinner"></span> Fetching rank and last matches…</div>
    {:else}
      {const r = $derived(profile.rank)}
      <section class="rank-row">
        <div class="box">
          <div class="label">Current rank</div>
          {@render rankBadge(r.tier, r.tier > 0 ? `${r.rr} RR` : null, true)}
        </div>
        <div class="box">
          <div class="label">Peak rank</div>
          {@render rankBadge(r.peak_tier, r.peak_act, true)}
        </div>
        <div class="box">
          <div class="label">This act</div>
          <div class="big-num">{pct(r.wins, r.games)}</div>
          <div class="sub">{r.wins}W / {r.games - r.wins}L</div>
        </div>
      </section>

      {#if profile.summary}
        {const s = $derived(profile.summary)}
        <h3>Last {s.matches} competitive</h3>
        <section class="tiles">
          <div class="tile"><div class="label">K/D</div><div class="big-num">{fmt(s.kd, 2)}</div><div class="sub">{s.kills}/{s.deaths}/{s.assists}</div></div>
          <div class="tile"><div class="label">HS%</div><div class="big-num">{s.hs_pct == null ? "—" : `${fmt(s.hs_pct)}%`}</div></div>
          <div class="tile"><div class="label">ACS</div><div class="big-num">{fmt(s.acs)}</div></div>
          <div class="tile"><div class="label">Win rate</div><div class="big-num">{pct(s.wins, s.matches)}</div><div class="sub">{s.wins}W / {s.matches - s.wins}L</div></div>
        </section>
      {/if}

      {#if profile.agents.length}
        <h3>Top agents</h3>
        <section class="agents">
          {#each profile.agents.slice(0, 4) as a (a.agent_id)}
            {const agent = $derived(assets.agent(a.agent_id))}
            <div class="agent-card">
              {#if agent}<img src={agent.displayIconSmall} alt="" />{/if}
              <div>
                <div class="strong">{agent?.displayName ?? "Unknown"}</div>
                <div class="sub">{a.matches} played · {pct(a.wins, a.matches)} WR · {fmt(a.kd, 2)} K/D</div>
              </div>
            </div>
          {/each}
        </section>
      {/if}

      <h3>Recent matches</h3>
      {#if profile.matches.length === 0}
        <p class="muted">No recent competitive matches.</p>
      {:else}
        <ul class="matches">
          {#each profile.matches as m (m.match_id)}
            {const agent = $derived(assets.agent(m.agent_id))}
            {const map = $derived(assets.map(m.map_id))}
            <li class="match {m.result}">
              {#if agent}<img class="agent-icon" src={agent.displayIconSmall} alt={agent.displayName} />{:else}<span class="agent-icon"></span>{/if}
              <div class="m-map">
                <div class="strong">{map?.displayName ?? "Unknown map"}</div>
                <div class="sub">{ago(m.started_at)}</div>
              </div>
              <div class="m-score {m.result}">{m.rounds_won}–{m.rounds_lost}</div>
              <div class="m-stat"><div class="strong">{m.kills}/{m.deaths}/{m.assists}</div><div class="sub">K/D/A</div></div>
              <div class="m-stat"><div class="strong">{fmt(m.acs)}</div><div class="sub">ACS</div></div>
              <div class="m-stat"><div class="strong">{m.hs_pct == null ? "—" : `${fmt(m.hs_pct)}%`}</div><div class="sub">HS</div></div>
              <div class={["m-rr", { up: (m.rr_change ?? 0) > 0, down: (m.rr_change ?? 0) < 0 }]}>
                {m.rr_change == null ? "" : `${m.rr_change > 0 ? "+" : ""}${m.rr_change} RR`}
              </div>
            </li>
          {/each}
        </ul>
      {/if}

      {#if profile.acts.length}
        <h3>Rank by act</h3>
        <table class="acts">
          <thead><tr><th>Act</th><th>Rank</th><th>Peak</th><th class="num">W / G</th></tr></thead>
          <tbody>
            {#each profile.acts as a (a.start + a.label)}
              <tr>
                <td class="muted">{a.label ?? "—"}</td>
                <td>{@render rankBadge(a.tier, null)}</td>
                <td>{@render rankBadge(a.peak_tier, null)}</td>
                <td class="num">{a.wins} / {a.games}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    {/if}
  </div>
</aside>

<style>
  .backdrop { position: fixed; inset: 0; background: rgba(5, 10, 15, 0.55); z-index: 10; }
  .panel {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(620px, 100vw);
    background: #141d27;
    border-left: 1px solid #252f3b;
    z-index: 11;
    display: flex;
    flex-direction: column;
    animation: slide 0.18s ease-out;
  }
  @keyframes slide { from { transform: translateX(40px); opacity: 0; } }

  .hero { background-color: #1f2731; background-size: cover; background-position: center; flex-shrink: 0; }
  .hero-inner {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    padding: 56px 20px 16px;
    background: linear-gradient(180deg, rgba(20, 29, 39, 0.2), rgba(20, 29, 39, 0.95));
  }
  .riot-id { font-size: 22px; }
  .name { font-weight: 700; }
  .tag { color: #a8b3ad; margin-left: 2px; }
  .you { margin-left: 8px; font-size: 10px; font-weight: 700; background: #f5c542; color: #0f1923; padding: 2px 6px; border-radius: 3px; text-transform: uppercase; vertical-align: middle; }
  .hero-actions { display: flex; gap: 8px; align-items: center; }
  button { font: inherit; cursor: pointer; border-radius: 4px; }
  .ghost { background: rgba(255, 255, 255, 0.08); color: #ece8e1; border: 1px solid #364150; padding: 6px 12px; font-size: 13px; }
  .ghost:hover { background: rgba(255, 255, 255, 0.14); }
  .close { background: none; border: none; color: #a8b3ad; font-size: 18px; padding: 4px 8px; }
  .close:hover { color: #fff; }

  .body { overflow-y: auto; padding: 16px 20px 32px; }
  h3 { font-size: 12px; text-transform: uppercase; letter-spacing: 1px; color: #7c8a83; margin: 24px 0 10px; }
  .label { font-size: 11px; text-transform: uppercase; color: #7c8a83; margin-bottom: 6px; }
  .sub { font-size: 11px; color: #7c8a83; }
  .muted { color: #7c8a83; }
  .strong { font-weight: 600; }
  .big-num { font-size: 20px; font-weight: 700; font-variant-numeric: tabular-nums; }

  .rank-row { display: grid; grid-template-columns: 1fr 1fr 0.8fr; gap: 10px; }
  .box, .tile { background: #1a222c; border-radius: 6px; padding: 12px; }
  .tiles { display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px; }

  .rank { display: flex; align-items: center; gap: 8px; white-space: nowrap; }
  .rank img { width: 24px; height: 24px; }
  .rank.big img { width: 40px; height: 40px; }
  .rank-name { font-weight: 600; }
  .rank.big .rank-name { font-size: 16px; }

  .agents { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .agent-card { display: flex; align-items: center; gap: 10px; background: #1a222c; border-radius: 6px; padding: 8px 10px; }
  .agent-card img { width: 36px; height: 36px; border-radius: 4px; }

  .matches { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .match {
    display: grid;
    grid-template-columns: 36px 1fr 64px 72px 48px 44px 60px;
    align-items: center;
    gap: 10px;
    background: #1a222c;
    border-radius: 6px;
    padding: 8px 10px;
    border-left: 3px solid #56625c;
  }
  .match.win { border-left-color: #4fd1a5; }
  .match.loss { border-left-color: #ff4655; }
  .agent-icon { width: 36px; height: 36px; border-radius: 4px; background: #252f3b; display: block; }
  .m-score { font-weight: 700; font-size: 16px; text-align: center; font-variant-numeric: tabular-nums; }
  .m-score.win { color: #4fd1a5; }
  .m-score.loss { color: #ff4655; }
  .m-stat { text-align: right; font-variant-numeric: tabular-nums; }
  .m-rr { text-align: right; font-weight: 600; font-size: 13px; color: #a8b3ad; font-variant-numeric: tabular-nums; }
  .m-rr.up { color: #4fd1a5; }
  .m-rr.down { color: #ff4655; }

  .acts { width: 100%; border-collapse: collapse; }
  .acts th { text-align: left; font-size: 11px; color: #7c8a83; text-transform: uppercase; padding: 6px 8px; font-weight: 600; }
  .acts td { padding: 6px 8px; border-top: 1px solid #252f3b; }
  .num { text-align: right; font-variant-numeric: tabular-nums; }

  .loading { display: flex; align-items: center; gap: 10px; color: #a8b3ad; padding: 24px 0; }
  .spinner { width: 16px; height: 16px; border: 2px solid #364150; border-top-color: #ff4655; border-radius: 50%; animation: spin 0.8s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .error { color: #ff4655; }
</style>
