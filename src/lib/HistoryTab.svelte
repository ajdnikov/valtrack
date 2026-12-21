<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { assets, queueName } from "./assets.svelte";
  import type { SavedMatch, SaveStatus } from "./types";

  let {
    saveStatus,
    version,
    onopenmatch,
  }: { saveStatus: SaveStatus | null; version: number; onopenmatch: (id: string) => void } = $props();

  let matches = $state<SavedMatch[]>([]);
  let loadError = $state<string | null>(null);

  let queue = $state("competitive");
  let mapFilter = $state("");
  let agentFilter = $state("");
  let resultFilter = $state("");
  let partyFilter = $state("");

  $effect(() => {
    version; // reload whenever a match is saved
    invoke<SavedMatch[]>("list_saved_matches")
      .then((m) => { matches = m; loadError = null; })
      .catch((e) => (loadError = String(e)));
  });

  let filtered = $derived(
    matches.filter(
      (m) =>
        (!queue || m.queue_id === queue) &&
        (!mapFilter || m.map_id === mapFilter) &&
        (!agentFilter || m.agent_id === agentFilter) &&
        (!resultFilter || m.result === resultFilter) &&
        (!partyFilter || (partyFilter === "solo" ? m.party_size <= 1 : m.party_size > 1)),
    ),
  );

  const uniq = (xs: (string | null)[]) => [...new Set(xs.filter((x): x is string => !!x))];
  let queues = $derived(uniq(matches.map((m) => m.queue_id)));
  let mapIds = $derived(uniq(matches.map((m) => m.map_id)));
  let agentIds = $derived(uniq(matches.map((m) => m.agent_id)));

  type Agg = { matches: number; wins: number; kills: number; deaths: number; assists: number; hs: number; hits: number; score: number; rounds: number; rr: number; rrGames: number };
  function aggregate(list: SavedMatch[]): Agg {
    const a: Agg = { matches: 0, wins: 0, kills: 0, deaths: 0, assists: 0, hs: 0, hits: 0, score: 0, rounds: 0, rr: 0, rrGames: 0 };
    for (const m of list) {
      a.matches++;
      if (m.result === "win") a.wins++;
      a.kills += m.kills; a.deaths += m.deaths; a.assists += m.assists;
      a.hs += m.headshots; a.hits += m.headshots + m.bodyshots + m.legshots;
      a.score += m.score; a.rounds += m.rounds;
      if (m.rr_change != null) { a.rr += m.rr_change; a.rrGames++; }
    }
    return a;
  }
  function groupBy(list: SavedMatch[], key: (m: SavedMatch) => string | null) {
    const groups = new Map<string, SavedMatch[]>();
    for (const m of list) {
      const k = key(m);
      if (!k) continue;
      groups.set(k, [...(groups.get(k) ?? []), m]);
    }
    return [...groups.entries()].map(([k, l]) => ({ key: k, agg: aggregate(l) })).sort((a, b) => b.agg.matches - a.agg.matches);
  }

  let total = $derived(aggregate(filtered));
  let byAgent = $derived(groupBy(filtered, (m) => m.agent_id));
  let byMap = $derived(groupBy(filtered, (m) => m.map_id));

  // Matches grouped by day.
  let days = $derived.by(() => {
    const out: { label: string; matches: SavedMatch[] }[] = [];
    for (const m of filtered) {
      const label = new Date(m.started_at).toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" });
      if (out.at(-1)?.label === label) out.at(-1)!.matches.push(m);
      else out.push({ label, matches: [m] });
    }
    return out;
  });

  const kd = (a: Agg) => (a.kills / Math.max(1, a.deaths)).toFixed(2);
  const wr = (a: Agg) => (a.matches ? `${Math.round((a.wins * 100) / a.matches)}%` : "—");
  const hs = (a: Agg) => (a.hits ? `${Math.round((a.hs * 100) / a.hits)}%` : "—");
  const acs = (a: Agg) => (a.rounds ? Math.round(a.score / a.rounds) : "—");
  const mapName = (id: string | null) => assets.map(id)?.displayName ?? "Unknown map";
  const agentName = (id: string | null) => assets.agent(id)?.displayName ?? "Unknown";
  const time = (ms: number) => new Date(ms).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  const kdClass = (k: number, d: number) => (k / Math.max(1, d) >= 1.2 ? "good" : k / Math.max(1, d) < 0.9 ? "bad" : "");
</script>

<div class="toolbar">
  <div class="filters">
    <select bind:value={queue} aria-label="Queue">
      <option value="">All modes</option>
      {#each queues as q}<option value={q}>{queueName(q)}</option>{/each}
    </select>
    <select bind:value={mapFilter} aria-label="Map">
      <option value="">All maps</option>
      {#each mapIds as id}<option value={id}>{mapName(id)}</option>{/each}
    </select>
    <select bind:value={agentFilter} aria-label="Agent">
      <option value="">All agents</option>
      {#each agentIds as id}<option value={id}>{agentName(id)}</option>{/each}
    </select>
    <select bind:value={resultFilter} aria-label="Result">
      <option value="">Wins & losses</option>
      <option value="win">Wins</option>
      <option value="loss">Losses</option>
      <option value="draw">Draws</option>
    </select>
    <select bind:value={partyFilter} aria-label="Party">
      <option value="">Solo & party</option>
      <option value="solo">Solo</option>
      <option value="party">With party</option>
    </select>
  </div>
  <div class="save-info">
    {#if saveStatus?.syncing}
      <span class="spinner"></span>
      {saveStatus.progress ? `Saving ${saveStatus.progress[0] + 1}/${saveStatus.progress[1]}…` : "Checking for new matches…"}
    {:else if saveStatus?.waiting_for_match}
      <span class="spinner"></span> Waiting for Riot to publish your last match…
    {:else}
      {saveStatus?.saved ?? matches.length} matches saved
    {/if}
    <button class="ghost" onclick={() => invoke("sync_matches")} disabled={saveStatus?.syncing}>Check now</button>
    <button class="ghost" onclick={() => invoke("open_data_dir")}>Open folder</button>
  </div>
</div>
{#if saveStatus?.error}<p class="error">Last save problem: {saveStatus.error}</p>{/if}
{#if loadError}<p class="error">{loadError}</p>{/if}

{#if matches.length === 0}
  <div class="empty">
    <h2>No saved matches yet</h2>
    <p class="muted">
      Every match you play is saved automatically. With Valorant open, your recent history is saved too
      (this waits until you're out of agent select or a match).
    </p>
  </div>
{:else if filtered.length === 0}
  <div class="empty"><p class="muted">No matches with these filters.</p></div>
{:else}
  <section class="tiles">
    <div class="tile"><div class="label">Matches</div><div class="big">{total.matches}</div><div class="sub">{total.wins}W / {total.matches - total.wins}L</div></div>
    <div class="tile"><div class="label">Win rate</div><div class="big">{wr(total)}</div></div>
    <div class="tile"><div class="label">K/D</div><div class="big">{kd(total)}</div><div class="sub">{total.kills}/{total.deaths}/{total.assists}</div></div>
    <div class="tile"><div class="label">HS%</div><div class="big">{hs(total)}</div></div>
    <div class="tile"><div class="label">ACS</div><div class="big">{acs(total)}</div></div>
    {#if total.rrGames}
      <div class="tile"><div class="label">RR</div><div class={["big", { good: total.rr > 0, bad: total.rr < 0 }]}>{total.rr > 0 ? "+" : ""}{total.rr}</div><div class="sub">over {total.rrGames} ranked</div></div>
    {/if}
  </section>

  <section class="breakdowns">
    {#each [{ title: "By agent", rows: byAgent, name: agentName, icon: (k: string) => assets.agent(k)?.displayIconSmall }, { title: "By map", rows: byMap, name: mapName, icon: (k: string) => assets.map(k)?.listViewIcon }] as b}
      <div class="panel">
        <h3>{b.title}</h3>
        <table>
          <thead><tr><th></th><th class="num">Games</th><th class="num">Win%</th><th class="num">K/D</th><th class="num">HS%</th><th class="num">ACS</th></tr></thead>
          <tbody>
            {#each b.rows.slice(0, 8) as r (r.key)}
              <tr>
                <td class="name-cell">
                  {#if b.icon(r.key)}<img src={b.icon(r.key)} alt="" class={b.title === "By map" ? "map-thumb" : "agent-thumb"} />{/if}
                  {b.name(r.key)}
                </td>
                <td class="num">{r.agg.matches}</td>
                <td class="num">{wr(r.agg)}</td>
                <td class="num">{kd(r.agg)}</td>
                <td class="num">{hs(r.agg)}</td>
                <td class="num">{acs(r.agg)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/each}
  </section>

  {#each days as day (day.label)}
    <h3 class="day">{day.label}</h3>
    <div class="matches">
      {#each day.matches as m (m.match_id)}
        {const agent = $derived(assets.agent(m.agent_id))}
        <button type="button" class="match {m.result}" onclick={() => onopenmatch(m.match_id)} title="Open this match in Duels, Map review and Why I died">
          {#if agent}<img class="agent-icon" src={agent.displayIconSmall} alt={agent.displayName} />{:else}<span class="agent-icon"></span>{/if}
          <div>
            <div class="strong">{mapName(m.map_id)}</div>
            <div class="sub">{queueName(m.queue_id)} · {time(m.started_at)}{m.party_size > 1 ? ` · party of ${m.party_size}` : ""}</div>
          </div>
          <div class="score {m.result}">{m.rounds_won}–{m.rounds_lost}</div>
          <div class="stat"><div class="strong">{m.kills}/{m.deaths}/{m.assists}</div><div class="sub">K/D/A</div></div>
          <div class="stat"><div class={["strong", kdClass(m.kills, m.deaths)]}>{(m.kills / Math.max(1, m.deaths)).toFixed(2)}</div><div class="sub">K/D</div></div>
          <div class="stat"><div class="strong">{m.rounds ? Math.round(m.score / m.rounds) : "—"}</div><div class="sub">ACS</div></div>
          <div class="stat">
            <div class="strong">{m.headshots + m.bodyshots + m.legshots ? `${Math.round((m.headshots * 100) / (m.headshots + m.bodyshots + m.legshots))}%` : "—"}</div>
            <div class="sub">HS</div>
          </div>
          <div class={["rr", { good: (m.rr_change ?? 0) > 0, bad: (m.rr_change ?? 0) < 0 }]}>
            {m.rr_change == null ? "" : `${m.rr_change > 0 ? "+" : ""}${m.rr_change} RR`}
          </div>
        </button>
      {/each}
    </div>
  {/each}
{/if}

<style>
  .toolbar { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; margin-bottom: 16px; }
  .filters { display: flex; gap: 8px; flex-wrap: wrap; }
  select {
    background: #1a222c;
    color: #ece8e1;
    border: 1px solid #2c3744;
    border-radius: 4px;
    padding: 6px 8px;
    font: inherit;
    font-size: 13px;
  }
  .save-info { display: flex; align-items: center; gap: 10px; color: #a8b3ad; font-size: 13px; }
  .ghost { background: rgba(255, 255, 255, 0.06); color: #ece8e1; border: 1px solid #2c3744; padding: 5px 10px; border-radius: 4px; font: inherit; font-size: 12px; cursor: pointer; }
  .ghost:hover:not(:disabled) { background: rgba(255, 255, 255, 0.12); }
  .ghost:disabled { opacity: 0.5; cursor: default; }
  .spinner { width: 12px; height: 12px; border: 2px solid #364150; border-top-color: #ff4655; border-radius: 50%; animation: spin 0.8s linear infinite; display: inline-block; }
  @keyframes spin { to { transform: rotate(360deg); } }

  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(120px, 1fr)); gap: 10px; margin-bottom: 16px; }
  .tile { background: #1a222c; border-radius: 6px; padding: 12px 14px; }
  .label { font-size: 11px; text-transform: uppercase; color: #7c8a83; margin-bottom: 4px; }
  .big { font-size: 22px; font-weight: 700; font-variant-numeric: tabular-nums; }
  .sub { font-size: 11px; color: #7c8a83; }
  .strong { font-weight: 600; }
  .muted { color: #7c8a83; }
  .good { color: #4fd1a5; }
  .bad { color: #ff6b76; }

  .breakdowns { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; margin-bottom: 8px; }
  .panel { background: #1a222c; border-radius: 6px; padding: 4px 0 8px; }
  .panel h3 { margin: 8px 14px; }
  h3 { font-size: 12px; text-transform: uppercase; letter-spacing: 1px; color: #7c8a83; }
  table { width: 100%; border-collapse: collapse; }
  th { font-size: 10px; color: #7c8a83; text-transform: uppercase; font-weight: 600; padding: 4px 14px; text-align: left; }
  td { padding: 5px 14px; border-top: 1px solid #252f3b; font-size: 13px; }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .name-cell { display: flex; align-items: center; gap: 8px; white-space: nowrap; }
  .agent-thumb { width: 22px; height: 22px; border-radius: 3px; }
  .map-thumb { width: 44px; height: 22px; object-fit: cover; border-radius: 3px; }

  .day { margin: 22px 0 8px; }
  .matches { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .match {
    display: grid;
    grid-template-columns: 38px minmax(140px, 1fr) 70px 80px 56px 52px 48px 70px;
    align-items: center;
    gap: 12px;
    background: #1a222c;
    border-radius: 6px;
    padding: 8px 12px;
    border: none;
    border-left: 3px solid #56625c;
    cursor: pointer;
    color: inherit;
    font: inherit;
    text-align: left;
    width: 100%;
  }
  .match:hover { background: #212b36; }
  .match.win { border-left-color: #4fd1a5; }
  .match.loss { border-left-color: #ff4655; }
  .agent-icon { width: 38px; height: 38px; border-radius: 4px; background: #252f3b; display: block; }
  .score { font-weight: 700; font-size: 17px; text-align: center; font-variant-numeric: tabular-nums; }
  .score.win { color: #4fd1a5; }
  .score.loss { color: #ff4655; }
  .stat { text-align: right; font-variant-numeric: tabular-nums; }
  .rr { text-align: right; font-weight: 600; font-size: 13px; color: #a8b3ad; }
  .rr.good { color: #4fd1a5; }
  .rr.bad { color: #ff4655; }

  .empty { text-align: center; padding: 60px 20px; }
  .empty p { max-width: 460px; margin: 8px auto; }
  .error { color: #ff4655; font-size: 13px; }
</style>
