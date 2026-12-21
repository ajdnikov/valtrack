<script lang="ts">
  import { assets, queueName } from "./assets.svelte";
  import { matchLabel, matchState } from "./match.svelte";

  let a = $derived(matchState.analysis);
  let map = $derived(assets.map(a?.map_id ?? null));
</script>

<div class="picker">
  <select
    value={matchState.selectedId ?? ""}
    onchange={(e) => matchState.select((e.currentTarget as HTMLSelectElement).value)}
    aria-label="Match"
  >
    {#each matchState.saved.slice(0, 100) as m (m.match_id)}
      <option value={m.match_id}>{matchLabel(m)}</option>
    {/each}
  </select>
  {#if matchState.loading}<span class="muted">Analysing…</span>{/if}
</div>

{#if a}
  <header class="banner" style:background-image={map ? `url(${map.splash})` : undefined}>
    <div class="inner">
      <div>
        <div class="map">{map?.displayName ?? "Unknown map"}</div>
        <div class="meta">{queueName(a.queue_id)} · {new Date(a.started_at).toLocaleString()}</div>
      </div>
      <div class="score {a.result}">{a.rounds_won} – {a.rounds_lost}</div>
    </div>
  </header>
{:else if matchState.error}
  <p class="error">{matchState.error}</p>
{/if}

<style>
  .picker { display: flex; align-items: center; gap: 12px; margin-bottom: 12px; }
  select {
    background: #1a222c;
    color: #ece8e1;
    border: 1px solid #2c3744;
    border-radius: 4px;
    padding: 7px 10px;
    font: inherit;
    font-size: 13px;
    min-width: 420px;
  }
  .banner { background-color: #1f2731; background-size: cover; background-position: center 40%; border-radius: 8px; overflow: hidden; margin-bottom: 16px; }
  .inner { display: flex; justify-content: space-between; align-items: center; padding: 14px 20px; background: linear-gradient(90deg, rgba(15, 25, 35, 0.95) 35%, rgba(15, 25, 35, 0.55)); }
  .map { font-size: 22px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.5px; }
  .meta { color: #a8b3ad; font-size: 13px; }
  .score { font-size: 28px; font-weight: 800; font-variant-numeric: tabular-nums; }
  .score.win { color: #4fd1a5; }
  .score.loss { color: #ff4655; }
  .muted { color: #7c8a83; font-size: 13px; }
  .error { color: #ff4655; }
</style>
