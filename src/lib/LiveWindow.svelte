<script lang="ts">
  // The separate window that opens when a match starts: the scoreboard of all 10 players
  // on top, and you vs. each enemy at the bottom.
  //
  // Riot shares no kills while a match is running, so during the match the scoreboard
  // shows each player's rank and recent form, and the duel panel shows your record
  // against these players from earlier saved matches. When the match ends and is saved,
  // both switch to this match's real numbers.
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { assets, queueName, titleCase } from "./assets.svelte";
  import type { Duel, HeadToHead, LiveMatch, LivePlayer, MatchAnalysis, PlayerRow, Status } from "./types";

  let { status, live, version }: { status: Status | null; live: LiveMatch | null; version: number } = $props();

  let final = $state<MatchAnalysis | null>(null);
  let history = $state<HeadToHead[]>([]);
  let historyLoading = $state(false);
  let pinned = $state(false);

  const PARTY_COLORS = ["#f5c542", "#4fd1a5", "#b388ff", "#64b5f6", "#ff8a65"];
  const partyColor = (n: number | null) => (n ? PARTY_COLORS[(n - 1) % PARTY_COLORS.length] : "transparent");

  let matchId = $derived(live?.match_id ?? null);
  let enemyIds = $derived(live?.players.filter((p) => !p.is_ally).map((p) => p.puuid) ?? []);
  let enemyKey = $derived(enemyIds.join(","));
  let map = $derived(assets.map(live?.map_id ?? null));
  let over = $derived(!!live && (live.ended || live.source === "Preview" || status?.phase !== "InGame"));
  let row = (puuid: string): PlayerRow | undefined => final?.players.find((r) => r.puuid === puuid);

  // A new match clears what the last one showed.
  $effect(() => {
    matchId;
    final = null;
    history = [];
  });

  // This match's real stats, once it's over and saved (retried whenever a match is saved).
  $effect(() => {
    version;
    const id = matchId;
    if (!id || !over || live?.source === "Pregame") return;
    invoke<MatchAnalysis>("get_match_analysis", { matchId: id })
      .then((a) => { if (id === matchId) final = a; })
      .catch(() => {}); // not saved yet
  });

  // Your record against these enemies in earlier matches.
  $effect(() => {
    const id = matchId;
    const puuids = enemyKey ? enemyKey.split(",") : [];
    if (!id || puuids.length === 0) return;
    historyLoading = true;
    invoke<HeadToHead[]>("get_head_to_head", { puuids, excludeMatch: id })
      .then((h) => { if (id === matchId) history = h; })
      .catch(() => {})
      .finally(() => (historyLoading = false));
  });

  const byAcs = (a: LivePlayer, b: LivePlayer) => (row(b.puuid)?.acs ?? 0) - (row(a.puuid)?.acs ?? 0);
  let allies = $derived.by(() => {
    const list = live?.players.filter((p) => p.is_ally) ?? [];
    return final ? [...list].sort(byAcs) : list;
  });
  let enemies = $derived.by(() => {
    const list = live?.players.filter((p) => !p.is_ally) ?? [];
    return final ? [...list].sort(byAcs) : list;
  });

  type Card = { player: LivePlayer; kills: number; deaths: number; detail: string; met: boolean; hs: number | null };
  let cards = $derived.by((): Card[] =>
    enemies.map((p) => {
      if (final) {
        const d: Duel | undefined = final.duels.find((x) => x.enemy === p.puuid);
        const kills = d?.kills ?? 0, deaths = d?.deaths ?? 0;
        const hs = d && d.hits ? Math.round((d.headshots * 100) / d.hits) : null;
        const detail = d ? `Openings ${d.opening_kills}–${d.opening_deaths} · Dmg ${d.damage_dealt}/${d.damage_taken}` : "No duels";
        return { player: p, kills, deaths, detail, met: !!d, hs };
      }
      const h = history.find((x) => x.enemy === p.puuid);
      if (!h) return { player: p, kills: 0, deaths: 0, detail: historyLoading ? "Checking…" : "First time you've met", met: false, hs: null };
      const hs = h.hits ? Math.round((h.headshots * 100) / h.hits) : null;
      return { player: p, kills: h.kills, deaths: h.deaths, detail: `${h.matches} earlier ${h.matches === 1 ? "match" : "matches"} · ${ago(h.last_played)}`, met: true, hs };
    }),
  );
  let totals = $derived(cards.reduce((t, c) => ({ k: t.k + c.kills, d: t.d + c.deaths }), { k: 0, d: 0 }));

  let score = $derived.by(() => {
    if (final) return { ally: final.rounds_won, enemy: final.rounds_lost };
    if (live?.source === "InGame" && status?.score_ally != null) return { ally: status.score_ally, enemy: status.score_enemy ?? 0 };
    return null;
  });

  let badge = $derived.by(() => {
    if (!live) return null;
    if (final) return { text: final.result === "win" ? "Victory" : final.result === "loss" ? "Defeat" : "Draw", cls: final.result };
    if (live.source === "Preview") return { text: "Last match", cls: "ended" };
    if (over) return { text: "Ended · saving…", cls: "ended" };
    return live.source === "Pregame" ? { text: "Agent select", cls: "pregame" } : { text: "Live", cls: "live" };
  });

  async function togglePin() {
    pinned = !pinned;
    await getCurrentWindow().setAlwaysOnTop(pinned).catch(() => (pinned = !pinned));
  }

  function ago(ms: number) {
    const days = Math.floor((Date.now() - ms) / 86_400_000);
    if (days < 1) return "today";
    if (days < 2) return "yesterday";
    if (days < 14) return `${days} days ago`;
    if (days < 60) return `${Math.floor(days / 7)} weeks ago`;
    return `${Math.floor(days / 30)} months ago`;
  }

  const fmt = (v: number | null | undefined, digits = 0) => (v == null ? "—" : v.toFixed(digits));
  const kdClass = (kd: number) => (kd >= 1.2 ? "good" : kd < 0.9 ? "bad" : "");
  const winRate = (p: LivePlayer) => (p.rank && p.rank.games > 0 ? Math.round((p.rank.wins * 100) / p.rank.games) : null);
  const displayName = (p: LivePlayer) =>
    p.hidden || !p.game_name ? assets.agent(p.agent_id)?.displayName ?? "Hidden" : p.game_name;
  const verdict = (k: number, d: number) => (k > d ? "won" : k < d ? "lost" : "even");
</script>

{#snippet team(title: string, players: LivePlayer[], side: "ally" | "enemy")}
  <section class="team {side}">
    <table>
      <colgroup>
        <col class="c-party" /><col class="c-player" /><col class="c-rank" />
        {#if final}<col class="c-kda" /><col span="4" class="c-num" />{/if}
        <col span="3" class="c-num" /><col class="c-num" /><col class="c-num" />
      </colgroup>
      <thead>
        <tr class="group">
          <th colspan="3" class="team-title">{title}</th>
          {#if final}<th colspan="5" class="grp this">This match</th>{/if}
          <th colspan="3" class="grp" title="Last 5 competitive matches">Recent form</th>
          <th colspan="2"></th>
        </tr>
        <tr>
          <th></th><th>Player</th><th>Rank</th>
          {#if final}
            <th class="num this">K / D / A</th><th class="num this">K/D</th><th class="num this">HS%</th><th class="num this">ACS</th><th class="num this" title="First kills">FK</th>
          {/if}
          <th class="num">K/D</th><th class="num">HS%</th><th class="num">ACS</th>
          <th class="num" title="Win rate this act">WR</th><th class="num">Lvl</th>
        </tr>
      </thead>
      <tbody>
        {#each players as p (p.puuid)}
          {const agent = $derived(assets.agent(p.agent_id))}
          {const r = $derived(row(p.puuid))}
          {const tier = $derived(p.rank ? assets.tier(p.rank.tier) : null)}
          <tr class={{ me: p.is_me }}>
            <td><span class="party" style:background={partyColor(p.party)} title={p.party ? `Party ${p.party}` : "Solo"}></span></td>
            <td>
              <div class="player">
                {#if agent}<img class={{ unlocked: !p.agent_locked }} src={agent.displayIconSmall} alt="" />{:else}<span class="ph"></span>{/if}
                <div class="who">
                  <div class="name-line">
                    {#if p.hidden}<span class="hidden" title="This player hides their name">{displayName(p)}</span>
                    {:else}<span class="name">{displayName(p)}</span>{#if p.tag_line}<span class="tag">#{p.tag_line}</span>{/if}{/if}
                    {#if p.is_me}<span class="you">You</span>{/if}
                  </div>
                  <div class="sub">{agent?.displayName ?? (p.agent_id ? "…" : "Picking")}</div>
                </div>
              </div>
            </td>
            <td>
              {#if p.rank}
                <div class="rank">
                  {#if tier?.smallIcon && p.rank.tier > 0}<img src={tier.smallIcon} alt="" />{/if}
                  <div>
                    <div class="rank-name" style:color={p.rank.tier > 0 ? assets.tierColor(p.rank.tier) : undefined}>
                      {p.rank.tier > 0 ? titleCase(tier?.tierName ?? `Tier ${p.rank.tier}`) : "Unranked"}
                      {#if p.rank.tier > 0}<span class="rr">{p.rank.rr} RR</span>{/if}
                    </div>
                    {#if p.rank.peak_tier > 0}
                      <div class="sub">Peak {titleCase(assets.tier(p.rank.peak_tier)?.tierName ?? "")}</div>
                    {/if}
                  </div>
                </div>
              {:else if p.rank_failed}<span class="muted">—</span>
              {:else}<span class="skeleton" style:width="90px"></span>{/if}
            </td>
            {#if final}
              {#if r}
                <td class="num this strong">{r.kills} / {r.deaths} / {r.assists}</td>
                <td class="num this {kdClass(r.deaths ? r.kills / r.deaths : r.kills)}">{fmt(r.deaths ? r.kills / r.deaths : r.kills, 2)}</td>
                <td class="num this">{r.hs_pct == null ? "—" : `${fmt(r.hs_pct)}%`}</td>
                <td class="num this">{fmt(r.acs)}</td>
                <td class="num this">{r.first_kills}</td>
              {:else}<td class="num this muted" colspan="5">—</td>{/if}
            {/if}
            {#if p.stats_loading}
              <td class="num"><span class="skeleton"></span></td><td class="num"><span class="skeleton"></span></td><td class="num"><span class="skeleton"></span></td>
            {:else if p.stats}
              <td class="num {kdClass(p.stats.kd)}" title="{p.stats.kills}/{p.stats.deaths}/{p.stats.assists} over {p.stats.matches} matches">{fmt(p.stats.kd, 2)}</td>
              <td class="num">{p.stats.hs_pct == null ? "—" : `${fmt(p.stats.hs_pct)}%`}</td>
              <td class="num">{fmt(p.stats.acs)}</td>
            {:else}
              <td class="num muted" colspan="3" title="No recent competitive matches">no recent comp</td>
            {/if}
            <td class="num">{#if winRate(p) != null}{winRate(p)}%{:else}<span class="muted">—</span>{/if}</td>
            <td class="num muted">{p.level ?? "—"}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>
{/snippet}

<div class="window">
  {#if live}
    <header style:background-image={map ? `url(${map.splash})` : undefined}>
      <div class="header-inner">
        <div>
          <div class="map">{map?.displayName ?? "Unknown map"}</div>
          <div class="meta">{queueName(live.queue_id)}</div>
        </div>
        <div class="header-right">
          {#if score}
            <div class="score"><span class="good">{score.ally}</span><span class="dash">–</span><span class="bad">{score.enemy}</span></div>
          {/if}
          {#if badge}<span class="badge {badge.cls}">{badge.text}</span>{/if}
          <button class={["pin", { on: pinned }]} onclick={togglePin} title="Keep this window above other windows">
            {pinned ? "Pinned" : "Pin on top"}
          </button>
        </div>
      </div>
    </header>

    <div class="board">
      {@render team("Your team", allies, "ally")}
      {#if live.source === "Pregame"}
        <section class="team enemy"><p class="note">Riot reveals the enemy team when the match loads.</p></section>
      {:else}
        {@render team("Enemy team", enemies, "enemy")}
      {/if}
    </div>

    {#if live.source !== "Pregame"}
      <section class="duels">
        <div class="duels-head">
          <div>
            <h2>You vs. enemies</h2>
            <div class="sub">
              {#if final}Kills you got on each enemy vs. times they killed you, this match.
              {:else}Your record against these players in earlier saved matches. This match's numbers appear about a minute after it ends.{/if}
            </div>
          </div>
          <div class="total" title="Total kills vs deaths in these matchups">
            <span class="label">{final ? "This match" : "All time"}</span>
            <span class="good">{totals.k}</span><span class="dash">–</span><span class="bad">{totals.d}</span>
          </div>
        </div>
        <div class="cards">
          {#each cards as c (c.player.puuid)}
            {const agent = $derived(assets.agent(c.player.agent_id))}
            {const v = $derived(verdict(c.kills, c.deaths))}
            <article class={["card", c.met && v]}>
              <div class="card-top">
                {#if agent}<img src={agent.displayIconSmall} alt="" />{:else}<span class="ph"></span>{/if}
                <div class="card-name" title={c.player.hidden ? "Hides their name" : undefined}>{displayName(c.player)}</div>
              </div>
              {#if c.met}
                <div class="kd"><span class="good">{c.kills}</span><span class="dash">–</span><span class="bad">{c.deaths}</span></div>
                <div class="bar"><span class="won" style:flex={c.kills || 0.001}></span><span class="lost" style:flex={c.deaths || 0.001}></span></div>
                <div class="sub">{c.detail}</div>
                {#if c.hs != null}<div class="sub">Your HS% on them: {c.hs}%</div>{/if}
              {:else}
                <div class="kd muted">–</div>
                <div class="sub">{c.detail}</div>
              {/if}
            </article>
          {/each}
        </div>
      </section>
    {/if}
  {:else}
    <div class="empty">
      <h2>Waiting for a match</h2>
      <p class="muted">This window fills in when you load into a match. You can close it; it opens again with your next match.</p>
    </div>
  {/if}
</div>

<style>
  .window { display: flex; flex-direction: column; height: 100vh; overflow: hidden; }
  header { background-color: #1f2731; background-size: cover; background-position: center 40%; flex-shrink: 0; }
  .header-inner {
    display: flex; justify-content: space-between; align-items: center; padding: 10px 16px;
    background: linear-gradient(90deg, rgba(15, 25, 35, 0.96) 35%, rgba(15, 25, 35, 0.65));
  }
  .map { font-size: 20px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.5px; }
  .meta { color: #a8b3ad; font-size: 12px; }
  .header-right { display: flex; align-items: center; gap: 14px; }
  .score { font-size: 24px; font-weight: 700; font-variant-numeric: tabular-nums; }
  .dash { color: #56625c; margin: 0 6px; }
  .badge { padding: 3px 9px; border-radius: 4px; font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.5px; }
  .badge.live { background: #ff4655; color: #fff; }
  .badge.pregame { background: #f5c542; color: #0f1923; }
  .badge.win { background: #4fd1a5; color: #0f1923; }
  .badge.loss { background: #ff4655; color: #fff; }
  .badge.ended, .badge.draw { background: #364150; color: #ece8e1; }
  .pin { background: rgba(255, 255, 255, 0.06); color: #a8b3ad; border: 1px solid #2c3744; border-radius: 4px; padding: 4px 10px; font: inherit; font-size: 12px; cursor: pointer; }
  .pin.on { color: #f5c542; border-color: #f5c542; }

  .board { flex: 2 1 0; min-height: 0; overflow-y: auto; padding: 10px 12px 0; }
  .team { background: #1a222c; border-radius: 6px; margin-bottom: 10px; overflow: hidden; }
  .team.ally { border-top: 2px solid #4fd1a5; }
  .team.enemy { border-top: 2px solid #ff4655; }
  .team-title { font-size: 12px; letter-spacing: 1px; text-transform: uppercase; }
  .ally .team-title { color: #4fd1a5; }
  .enemy .team-title { color: #ff4655; }
  .note { color: #7c8a83; padding: 12px 14px; margin: 0; }

  table { width: 100%; border-collapse: collapse; table-layout: fixed; }
  th { text-align: left; font-size: 10px; color: #7c8a83; font-weight: 600; text-transform: uppercase; padding: 5px 8px; white-space: nowrap; }
  tr.group th { padding-top: 7px; padding-bottom: 0; }
  th.grp { text-align: center; border-bottom: 1px solid #2c3744; }
  th.grp.this { color: #f5c542; border-bottom-color: #f5c542; }
  td { padding: 4px 8px; border-top: 1px solid #252f3b; vertical-align: middle; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  tr.me td { background: rgba(245, 197, 66, 0.07); }
  td.this { background: rgba(245, 197, 66, 0.035); }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .strong { font-weight: 600; }
  .good { color: #4fd1a5; }
  .bad { color: #ff6b76; }
  .muted { color: #7c8a83; }
  .sub { font-size: 11px; color: #7c8a83; }
  .c-party { width: 14px; }
  .c-player { width: 25%; }
  .c-rank { width: 19%; }
  .c-kda { width: 92px; }
  .party { display: block; width: 4px; height: 30px; border-radius: 2px; }

  .player { display: flex; align-items: center; gap: 8px; }
  .player img, .ph { width: 30px; height: 30px; border-radius: 4px; background: #252f3b; display: inline-block; flex-shrink: 0; }
  .player img.unlocked { opacity: 0.45; }
  .name { font-weight: 600; }
  .tag { color: #7c8a83; margin-left: 2px; font-size: 12px; }
  .hidden { font-style: italic; color: #a8b3ad; }
  .you { margin-left: 6px; font-size: 9px; font-weight: 700; background: #f5c542; color: #0f1923; padding: 1px 4px; border-radius: 3px; text-transform: uppercase; }
  .rank { display: flex; align-items: center; gap: 6px; }
  .rank img { width: 26px; height: 26px; }
  .rank-name { font-weight: 600; font-size: 13px; }
  .rr { color: #7c8a83; font-weight: 400; font-size: 11px; margin-left: 4px; }

  .skeleton {
    display: inline-block; width: 30px; height: 11px; border-radius: 3px;
    background: linear-gradient(90deg, #252f3b 25%, #303c4a 50%, #252f3b 75%); background-size: 200% 100%;
    animation: shimmer 1.2s infinite;
  }
  @keyframes shimmer { to { background-position: -200% 0; } }

  .duels { flex: 1 1 0; min-height: 210px; display: flex; flex-direction: column; background: #141d27; border-top: 1px solid #252f3b; padding: 10px 12px 12px; }
  .duels-head { display: flex; justify-content: space-between; align-items: flex-end; gap: 16px; margin-bottom: 8px; }
  .duels h2 { margin: 0; font-size: 13px; text-transform: uppercase; letter-spacing: 1px; }
  .total { font-size: 20px; font-weight: 700; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .total .label { font-size: 10px; color: #7c8a83; text-transform: uppercase; font-weight: 600; margin-right: 8px; letter-spacing: 0.5px; }
  .cards { flex: 1; min-height: 0; display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); gap: 8px; }
  .card { background: #1a222c; border-radius: 6px; padding: 10px; display: flex; flex-direction: column; gap: 4px; min-width: 0; overflow: hidden; }
  .card.won { background: linear-gradient(180deg, rgba(79, 209, 165, 0.12), #1a222c 60%); }
  .card.lost { background: linear-gradient(180deg, rgba(255, 70, 85, 0.12), #1a222c 60%); }
  .card-top { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .card-top img, .card-top .ph { width: 28px; height: 28px; border-radius: 4px; }
  .card-name { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .kd { font-size: 26px; font-weight: 700; font-variant-numeric: tabular-nums; line-height: 1.1; margin-top: 2px; }
  .bar { display: flex; height: 4px; border-radius: 2px; overflow: hidden; gap: 2px; background: #252f3b; }
  .bar .won { background: #4fd1a5; }
  .bar .lost { background: #ff4655; }

  .empty { margin: auto; text-align: center; padding: 40px; max-width: 420px; }
  .empty h2 { margin: 0 0 8px; }
</style>
