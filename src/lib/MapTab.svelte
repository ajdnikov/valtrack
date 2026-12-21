<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { assets, killCause, roundTime } from "./assets.svelte";
  import MatchPicker from "./MatchPicker.svelte";
  import { matchState, playerLabel } from "./match.svelte";
  import type { DeathReport, KillEvent, Pos } from "./types";

  let mode = $state<"match" | "all">("match");
  let round = $state<number | null>(null); // null = all rounds
  let step = $state(0);
  let sideFilter = $state<"" | "attack" | "defense">("");
  let showKills = $state(true);
  let showDeaths = $state(true);

  let a = $derived(matchState.analysis);
  let mapId = $derived(a?.map_id ?? null);
  let map = $derived(assets.map(mapId));

  // Reset the view when the match changes.
  $effect(() => {
    matchState.selectedId;
    round = null;
    step = 0;
  });

  const S = 1000;
  function pt(p: Pos | null) {
    if (!p) return null;
    const m = assets.toMap(mapId, p);
    return m ? { x: m.x * S, y: m.y * S } : null;
  }
  /** End point of a short line showing which way someone faces. */
  function facing(p: Pos, view: number) {
    return pt({ x: p.x + Math.cos(view) * 400, y: p.y + Math.sin(view) * 400 });
  }

  let roundKills = $derived(round == null || !a ? [] : a.kills.filter((k) => k.round === round));
  let current = $derived<KillEvent | null>(roundKills[Math.min(step, roundKills.length - 1)] ?? null);
  let myKills = $derived(a ? a.kills.filter((k) => k.killer === a.me) : []);
  let myDeaths = $derived(a ? a.kills.filter((k) => k.victim === a.me) : []);
  let roundInfo = $derived(round == null ? null : a?.rounds.find((r) => r.num === round));

  // All matches on this map.
  let report = $state<DeathReport | null>(null);
  let reportError = $state<string | null>(null);
  let reportFor = $state<string | null>(null);
  $effect(() => {
    if (mode !== "all" || !mapId || reportFor === mapId) return;
    const id = mapId;
    reportFor = id;
    report = null;
    reportError = null;
    invoke<DeathReport>("get_death_report", { mapId: id, queue: null, limit: 200 })
      .then((r) => { if (reportFor === id) report = r; })
      .catch((e) => (reportError = String(e)));
  });
  let reportDeaths = $derived(report?.deaths.filter((d) => !sideFilter || d.side === sideFilter) ?? []);
  let reportKills = $derived(report?.kills.filter((k) => !sideFilter || k.side === sideFilter) ?? []);

  function selectRound(r: number | null) {
    round = r;
    step = 0;
  }
  function onkeydown(e: KeyboardEvent) {
    if (mode !== "match" || round == null) return;
    if (e.key === "ArrowRight") step = Math.min(step + 1, roundKills.length - 1);
    if (e.key === "ArrowLeft") step = Math.max(step - 1, 0);
  }
  const teamColor = (team: string) => (team === a?.my_team ? "#4fd1a5" : "#ff4655");
</script>

<svelte:window {onkeydown} />

<MatchPicker />

{#if a}
  <div class="modes">
    <button class={{ on: mode === "match" }} onclick={() => (mode = "match")}>This match</button>
    <button class={{ on: mode === "all" }} onclick={() => (mode = "all")}>All my games on {map?.displayName ?? "this map"}</button>
  </div>

  <div class="layout">
    <div class="map-wrap">
      {#if !map?.displayIcon}
        <p class="muted pad">No minimap available for this map.</p>
      {:else}
        <svg viewBox="0 0 {S} {S}" role="img" aria-label="Minimap">
          <image href={map.displayIcon} width={S} height={S} opacity="0.85" />

          {#if mode === "match" && round == null}
            {#if showDeaths}
              {#each myDeaths as k (k.round + "-" + k.time_ms)}
                {const v = $derived(pt(k.victim_pos))}
                {const kp = $derived(pt(k.killer_pos))}
                {#if v}
                  {#if kp}<line x1={kp.x} y1={kp.y} x2={v.x} y2={v.y} class="line-death" />{/if}
                  <g class="x-mark" transform="translate({v.x} {v.y})"><path d="M-9 -9 L9 9 M9 -9 L-9 9" /></g>
                  <text x={v.x + 11} y={v.y + 4} class="lbl">R{k.round + 1}</text>
                {/if}
              {/each}
            {/if}
            {#if showKills}
              {#each myKills as k (k.round + "-" + k.time_ms)}
                {const v = $derived(pt(k.victim_pos))}
                {const kp = $derived(pt(k.killer_pos))}
                {#if v}
                  {#if kp}<line x1={kp.x} y1={kp.y} x2={v.x} y2={v.y} class="line-kill" />{/if}
                  <circle cx={v.x} cy={v.y} r="8" class="kill-dot" />
                {/if}
              {/each}
            {/if}
          {:else if mode === "match" && current}
            {#if roundInfo?.plant_pos}
              {const pp = $derived(pt(roundInfo.plant_pos))}
              {#if pp && roundInfo.plant_time != null && roundInfo.plant_time <= current.time_ms}
                <rect x={pp.x - 9} y={pp.y - 9} width="18" height="18" class="spike" transform="rotate(45 {pp.x} {pp.y})" />
              {/if}
            {/if}
            {#each current.positions as p (p.puuid)}
              {const c = $derived(pt(p.pos))}
              {const f = $derived(facing(p.pos, p.view))}
              {#if c}
                {#if f}<line x1={c.x} y1={c.y} x2={f.x} y2={f.y} stroke={teamColor(p.team)} class="view" />{/if}
                <circle cx={c.x} cy={c.y} r={p.puuid === a.me ? 12 : 9} fill={teamColor(p.team)} class={{ dot: true, me: p.puuid === a.me, killer: p.puuid === current.killer }} />
                <text x={c.x + 13} y={c.y + 4} class="lbl">{playerLabel(a, p.puuid)}</text>
              {/if}
            {/each}
            {const v = $derived(pt(current.victim_pos))}
            {const kp = $derived(pt(current.killer_pos))}
            {#if v}
              {#if kp}<line x1={kp.x} y1={kp.y} x2={v.x} y2={v.y} class="shot" />{/if}
              <g class="victim" transform="translate({v.x} {v.y})"><path d="M-11 -11 L11 11 M11 -11 L-11 11" stroke={teamColor(current.victim_team)} /></g>
              <text x={v.x + 13} y={v.y - 8} class="lbl victim-lbl">{playerLabel(a, current.victim)}</text>
            {/if}
          {:else if mode === "all"}
            {#each reportDeaths as d, i (i)}
              {const v = $derived(pt(d.pos))}
              {#if v && showDeaths}<circle cx={v.x} cy={v.y} r="14" class="heat-death" />{/if}
            {/each}
            {#each reportKills as k, i (i)}
              {const v = $derived(pt(k.pos))}
              {#if v && showKills}<circle cx={v.x} cy={v.y} r="10" class="heat-kill" />{/if}
            {/each}
          {/if}
        </svg>
      {/if}
    </div>

    <aside class="side">
      <div class="toggles">
        <label><input type="checkbox" bind:checked={showDeaths} /> <span class="sw death"></span> {mode === "all" ? "Where I died" : "My deaths"}</label>
        <label><input type="checkbox" bind:checked={showKills} /> <span class="sw kill"></span> {mode === "all" ? "Where my victims died" : "My kills"}</label>
      </div>

      {#if mode === "match"}
        <h3>Rounds</h3>
        <div class="rounds">
          <button class={{ on: round == null }} onclick={() => selectRound(null)}>All</button>
          {#each a.rounds as r (r.num)}
            <button
              class={{ on: round === r.num, won: r.winning_team === a.my_team, lost: r.winning_team !== a.my_team, died: myDeaths.some((k) => k.round === r.num) }}
              onclick={() => selectRound(r.num)}
              title={`Round ${r.num + 1}: ${r.winning_team === a.my_team ? "won" : "lost"} (${r.result})`}
            >{r.num + 1}</button>
          {/each}
        </div>
        <p class="hint">Red underline = you died that round. Pick a round to replay it kill by kill (← → keys).</p>

        {#if round != null}
          {#if roundInfo}
            <p class="round-info">
              Round {round + 1} · {roundInfo.winning_team === a.my_team ? "Won" : "Lost"} · {roundInfo.result}
              {#if roundInfo.attackers}· you {roundInfo.attackers === a.my_team ? "attacked" : "defended"}{/if}
              {#if roundInfo.plant_site}· planted {roundInfo.plant_site} at {roundTime(roundInfo.plant_time ?? 0)}{/if}
            </p>
          {/if}
          {#if roundKills.length === 0}
            <p class="muted">No kills this round.</p>
          {:else}
            <div class="stepper">
              <button onclick={() => (step = Math.max(0, step - 1))} disabled={step === 0}>‹</button>
              <span>Kill {Math.min(step, roundKills.length - 1) + 1} / {roundKills.length}</span>
              <button onclick={() => (step = Math.min(roundKills.length - 1, step + 1))} disabled={step >= roundKills.length - 1}>›</button>
            </div>
            <ol class="feed">
              {#each roundKills as k, i (k.time_ms + k.victim)}
                <li class={{ on: i === step, mine: k.killer === a.me, me_dead: k.victim === a.me }}>
                  <button onclick={() => (step = i)}>
                    <span class="t">{roundTime(k.time_ms)}</span>
                    <span style:color={teamColor(k.killer_team)}>{playerLabel(a, k.killer)}</span>
                    <span class="muted">› {killCause(k.weapon, k.damage_type, k.ability)} ›</span>
                    <span style:color={teamColor(k.victim_team)}>{playerLabel(a, k.victim)}</span>
                  </button>
                </li>
              {/each}
            </ol>
            <p class="hint">Dots show where everyone was at that moment; the short line shows where they were looking.</p>
          {/if}
        {:else}
          <p class="muted small">{myDeaths.length} deaths and {myKills.length} kills this match. Lines connect killer and victim.</p>
        {/if}
      {:else}
        <h3>Side</h3>
        <div class="rounds">
          <button class={{ on: sideFilter === "" }} onclick={() => (sideFilter = "")}>Both</button>
          <button class={{ on: sideFilter === "attack" }} onclick={() => (sideFilter = "attack")}>Attack</button>
          <button class={{ on: sideFilter === "defense" }} onclick={() => (sideFilter = "defense")}>Defense</button>
        </div>
        {#if reportError}<p class="error">{reportError}</p>
        {:else if !report}<p class="muted">Loading your games on this map…</p>
        {:else}
          <p class="muted small">
            {report.matches} saved matches on {map?.displayName}: {reportDeaths.length} deaths and {reportKills.length} kills shown.
            Bright clusters are spots you keep dying (or winning fights) at.
          </p>
        {/if}
      {/if}
    </aside>
  </div>
{/if}

<style>
  .modes { display: flex; gap: 6px; margin-bottom: 12px; }
  .modes button, .rounds button, .stepper button {
    background: #1a222c; color: #a8b3ad; border: 1px solid #2c3744; border-radius: 4px; padding: 6px 12px; font: inherit; font-size: 13px; cursor: pointer;
  }
  .modes button.on, .rounds button.on { background: #ff4655; color: #fff; border-color: #ff4655; }
  .layout { display: grid; grid-template-columns: minmax(360px, 640px) minmax(260px, 1fr); gap: 16px; align-items: start; }
  .map-wrap { background: #141d27; border-radius: 8px; overflow: hidden; aspect-ratio: 1; }
  svg { width: 100%; height: 100%; display: block; }
  .lbl { fill: #ece8e1; font-size: 18px; paint-order: stroke; stroke: #0f1923; stroke-width: 4px; }
  .victim-lbl { font-weight: 700; }
  .x-mark path { stroke: #ff4655; stroke-width: 4; stroke-linecap: round; }
  .victim path { stroke-width: 5; stroke-linecap: round; }
  .kill-dot { fill: #4fd1a5; stroke: #0f1923; stroke-width: 2; }
  .line-death { stroke: #ff4655; stroke-width: 2; stroke-dasharray: 6 5; opacity: 0.7; }
  .line-kill { stroke: #4fd1a5; stroke-width: 2; stroke-dasharray: 6 5; opacity: 0.5; }
  .shot { stroke: #f5c542; stroke-width: 3; stroke-dasharray: 8 6; }
  .dot { stroke: #0f1923; stroke-width: 2; }
  .dot.me { stroke: #f5c542; stroke-width: 4; }
  .dot.killer { stroke: #fff; stroke-width: 3; }
  .view { stroke-width: 3; opacity: 0.8; }
  .spike { fill: #f5c542; stroke: #0f1923; stroke-width: 2; }
  .heat-death { fill: #ff4655; opacity: 0.28; }
  .heat-kill { fill: #4fd1a5; opacity: 0.28; }

  .side { background: #1a222c; border-radius: 8px; padding: 12px 14px; }
  h3 { font-size: 12px; text-transform: uppercase; letter-spacing: 1px; color: #7c8a83; margin: 14px 0 8px; }
  .toggles { display: flex; flex-direction: column; gap: 6px; font-size: 13px; }
  .toggles label { display: flex; align-items: center; gap: 6px; cursor: pointer; }
  .sw { width: 10px; height: 10px; border-radius: 50%; display: inline-block; }
  .sw.death { background: #ff4655; }
  .sw.kill { background: #4fd1a5; }
  .rounds { display: flex; flex-wrap: wrap; gap: 4px; }
  .rounds button { padding: 4px 0; width: 34px; font-size: 12px; }
  .rounds button:first-child { width: auto; padding: 4px 10px; }
  .rounds button.won:not(.on) { color: #4fd1a5; }
  .rounds button.lost:not(.on) { color: #ff6b76; }
  .rounds button.died { box-shadow: inset 0 -3px 0 #ff4655; }
  .hint, .small { font-size: 12px; color: #7c8a83; }
  .round-info { font-size: 13px; color: #a8b3ad; }
  .stepper { display: flex; align-items: center; gap: 10px; margin: 8px 0; font-size: 13px; }
  .stepper button:disabled { opacity: 0.4; cursor: default; }
  .feed { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 2px; }
  .feed button { width: 100%; text-align: left; background: none; border: none; color: #ece8e1; font: inherit; font-size: 12px; padding: 5px 6px; border-radius: 4px; cursor: pointer; display: flex; gap: 6px; flex-wrap: wrap; }
  .feed li.on button { background: #252f3b; }
  .feed li.me_dead button { box-shadow: inset 3px 0 0 #ff4655; }
  .feed li.mine button { box-shadow: inset 3px 0 0 #4fd1a5; }
  .t { color: #7c8a83; font-variant-numeric: tabular-nums; }
  .muted { color: #7c8a83; }
  .pad { padding: 20px; }
  .error { color: #ff4655; }
</style>
