<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { assets, killCause, queueName, roundTime } from "./assets.svelte";
  import MatchPicker from "./MatchPicker.svelte";
  import { matchState } from "./match.svelte";
  import type { DeathReport, DeathTag } from "./types";

  let { version }: { version: number } = $props();

  let limit = $state(30);
  let queue = $state("competitive");
  let mapFilter = $state("");
  let report = $state<DeathReport | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);

  $effect(() => {
    version;
    const args = { mapId: mapFilter || null, queue: queue || null, limit };
    loading = true;
    error = null;
    invoke<DeathReport>("get_death_report", args)
      .then((r) => (report = r))
      .catch((e) => (error = String(e)))
      .finally(() => (loading = false));
  });

  const TAGS: Record<DeathTag, { label: string; why: string; bad: boolean }> = {
    first_death: { label: "First death", why: "You were the first player to die in the round.", bad: true },
    not_traded: { label: "Not traded", why: "No teammate killed your killer within 3 seconds.", bad: true },
    traded: { label: "Traded", why: "A teammate killed your killer within 3 seconds.", bad: false },
    isolated: { label: "Isolated", why: "No teammate within 15 m of you.", bad: true },
    outnumbered: { label: "Outnumbered", why: "More enemies than teammates were alive.", bad: true },
    facing_away: { label: "Facing away", why: "You were looking more than 100° away from your killer.", bad: true },
    gun_disadvantage: { label: "Weaker buy", why: "Your loadout was worth much less than your killer's.", bad: true },
    post_plant: { label: "After plant", why: "You died after the spike was planted.", bad: false },
    long_range: { label: "Long range", why: "Killed from more than 25 m away.", bad: false },
    close_range: { label: "Close range", why: "Killed from under 5 m.", bad: false },
  };
  const ORDER: DeathTag[] = ["first_death", "not_traded", "isolated", "outnumbered", "facing_away", "gun_disadvantage", "post_plant", "long_range", "close_range", "traded"];

  let deaths = $derived(report?.deaths.length ?? 0);
  const rate = (t: DeathTag) => (deaths ? ((report?.tag_counts[t] ?? 0) * 100) / deaths : 0);

  // Spots where you died repeatedly (only meaningful for one map).
  let hotspots = $derived.by(() => {
    if (!report || !mapFilter) return [];
    const cells = new Map<string, number>();
    for (const d of report.deaths) {
      const m = assets.toMap(mapFilter, d.pos);
      if (!m) continue;
      const key = `${Math.floor(m.x * 12)},${Math.floor(m.y * 12)}`;
      cells.set(key, (cells.get(key) ?? 0) + 1);
    }
    return [...cells.values()].filter((n) => n >= 3).sort((a, b) => b - a);
  });

  let tips = $derived.by(() => {
    if (!report || deaths < 5) return [];
    const out: string[] = [];
    const r = (t: DeathTag) => Math.round(rate(t));
    const [ow, ol] = report.opening_duels;
    if (rate("first_death") >= 20)
      out.push(`You die first in ${r("first_death")}% of your deaths. Early on, take fights where a teammate can trade you, or use utility to get information before peeking.`);
    if (ol > ow * 1.25 && ow + ol >= 5)
      out.push(`You lose more opening duels than you win (${ow}–${ol}). Take fewer dry first peeks; let the duelist entry or flash for yourself.`);
    if (rate("not_traded") >= 60)
      out.push(`${r("not_traded")}% of your deaths are never traded. Play closer to a teammate so a death still gets something back.`);
    if (rate("isolated") >= 30)
      out.push(`In ${r("isolated")}% of your deaths no teammate was within 15 m. You're often fighting alone; group up or hold crossfires.`);
    if (rate("facing_away") >= 12)
      out.push(`${r("facing_away")}% of the time you were looking the wrong way. Watch flanks, clear angles one at a time, and listen for footsteps.`);
    if (rate("outnumbered") >= 45)
      out.push(`You often die outnumbered (${r("outnumbered")}%). When your team is down players, play for time and info instead of taking a fight.`);
    if (rate("gun_disadvantage") >= 15)
      out.push(`${r("gun_disadvantage")}% of your deaths come on a weaker buy. On eco rounds, stack up for close fights or save instead of taking long duels.`);
    if (rate("post_plant") >= 30)
      out.push(`Many deaths come after the plant (${r("post_plant")}%). After planting, play off the spike from safe angles and let them come to you.`);
    if (rate("long_range") >= 35)
      out.push(`${r("long_range")}% of your deaths are at long range. Avoid long sightlines unless you have a rifle/Operator and the first shot.`);
    if (rate("close_range") >= 35)
      out.push(`${r("close_range")}% of your deaths are at close range. Clear tight corners with utility, and pre-aim common close spots.`);
    if (hotspots.length && hotspots[0] >= 3)
      out.push(`You died ${hotspots[0]} times at the same spot on ${assets.map(mapFilter)?.displayName}. Open Map review → "All my games" to see where, and try a different angle there.`);
    if (!out.length) out.push("No big weak spot stands out in these games. Keep it up, and check Duels for which players beat you.");
    return out;
  });

  let mapIds = $derived([...new Set(matchState.saved.map((m) => m.map_id).filter((x): x is string => !!x))]);
  let queues = $derived([...new Set(matchState.saved.map((m) => m.queue_id).filter((x): x is string => !!x))]);
  let a = $derived(matchState.analysis);
  const money = (v: number | null) => (v == null ? "—" : `¤${v}`);
</script>

<div class="filters">
  <select bind:value={queue} aria-label="Mode">
    <option value="">All modes</option>
    {#each queues as q}<option value={q}>{queueName(q)}</option>{/each}
  </select>
  <select bind:value={mapFilter} aria-label="Map">
    <option value="">All maps</option>
    {#each mapIds as id}<option value={id}>{assets.map(id)?.displayName ?? id}</option>{/each}
  </select>
  <select bind:value={limit} aria-label="How many matches">
    <option value={10}>Last 10 matches</option>
    <option value={30}>Last 30 matches</option>
    <option value={100}>Last 100 matches</option>
  </select>
  {#if loading}<span class="muted">Analysing…</span>{/if}
</div>
{#if error}<p class="error">{error}</p>{/if}

{#if report && report.matches === 0}
  <div class="empty"><h2>No saved matches for these filters</h2><p class="muted">Matches are saved automatically after you play.</p></div>
{:else if report}
  <section class="overview">
    <div class="tile"><div class="label">Deaths analysed</div><div class="big">{deaths}</div><div class="sub">in {report.matches} matches · {(deaths / Math.max(1, report.rounds)).toFixed(2)} per round</div></div>
    <div class="tile"><div class="label">Opening duels</div><div class="big">{report.opening_duels[0]} – {report.opening_duels[1]}</div><div class="sub">won – lost</div></div>
    <div class="tile"><div class="label">Traded deaths</div><div class="big">{Math.round(rate("traded"))}%</div><div class="sub">a teammate got your killer</div></div>
  </section>

  <div class="two">
    <section class="panel">
      <h3>How you die</h3>
      {#each ORDER as t}
        <div class="tagrow" title={TAGS[t].why}>
          <span class="tagname">{TAGS[t].label}</span>
          <span class="track"><span class={["fill", { bad: TAGS[t].bad }]} style:width="{Math.min(100, rate(t))}%"></span></span>
          <span class="pct">{Math.round(rate(t))}%</span>
        </div>
      {/each}
      <p class="sub">Hover a row for what it means. A death can have several tags.</p>
    </section>
    <section class="panel">
      <h3>How to improve</h3>
      <ul class="tips">
        {#each tips as tip}<li>{tip}</li>{/each}
        {#if deaths < 5}<li class="muted">Play a few more matches for tips.</li>{/if}
      </ul>
    </section>
  </div>
{/if}

<h3 class="section">Every death in one match</h3>
<MatchPicker />
{#if a}
  {#if a.my_deaths.length === 0}
    <p class="muted">You didn't die this match.</p>
  {:else}
    <ul class="deaths">
      {#each a.my_deaths as d (d.round + "-" + d.time_ms)}
        {const killer = $derived(assets.agent(d.killer_agent))}
        <li>
          <div class="when"><div class="strong">Round {d.round + 1}</div><div class="sub">{roundTime(d.time_ms)}{d.side ? ` · ${d.side}` : ""}</div></div>
          <div class="killer">
            {#if killer}<img src={killer.displayIconSmall} alt="" />{/if}
            <div>
              <div class="strong">{killer?.displayName ?? "Unknown"}</div>
              <div class="sub">{killCause(d.weapon, d.damage_type, d.ability)}{d.distance_m != null ? ` · ${Math.round(d.distance_m)} m` : ""}</div>
            </div>
          </div>
          <div class="ctx">
            <div>{d.allies_alive + 1}v{d.enemies_alive} when you died</div>
            <div class="sub">Your buy {money(d.my_loadout)} vs {money(d.killer_loadout)}</div>
          </div>
          <div class="chips">
            {#each d.tags as t}
              <span class={["chip", { bad: TAGS[t]?.bad, good: t === "traded" }]} title={TAGS[t]?.why}>{TAGS[t]?.label ?? t}</span>
            {/each}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
{/if}

<style>
  .filters { display: flex; gap: 8px; align-items: center; margin-bottom: 14px; flex-wrap: wrap; }
  select { background: #1a222c; color: #ece8e1; border: 1px solid #2c3744; border-radius: 4px; padding: 6px 8px; font: inherit; font-size: 13px; }
  .overview { display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; margin-bottom: 12px; }
  .tile, .panel { background: #1a222c; border-radius: 6px; padding: 12px 14px; }
  .label { font-size: 11px; text-transform: uppercase; color: #7c8a83; margin-bottom: 4px; }
  .big { font-size: 22px; font-weight: 700; font-variant-numeric: tabular-nums; }
  .sub { font-size: 11px; color: #7c8a83; }
  .strong { font-weight: 600; }
  .muted { color: #7c8a83; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  h3 { font-size: 12px; text-transform: uppercase; letter-spacing: 1px; color: #7c8a83; margin: 0 0 10px; }
  h3.section { margin: 26px 0 10px; }
  .tagrow { display: grid; grid-template-columns: 110px 1fr 40px; align-items: center; gap: 10px; margin-bottom: 7px; font-size: 13px; cursor: help; }
  .track { height: 8px; background: #252f3b; border-radius: 4px; overflow: hidden; }
  .fill { display: block; height: 100%; background: #7c8a83; border-radius: 4px; }
  .fill.bad { background: #ff4655; }
  .pct { text-align: right; font-variant-numeric: tabular-nums; }
  .tips { margin: 0; padding-left: 18px; display: flex; flex-direction: column; gap: 10px; font-size: 13px; line-height: 1.45; }
  .deaths { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 6px; }
  .deaths li { display: grid; grid-template-columns: 90px 190px 170px 1fr; gap: 12px; align-items: center; background: #1a222c; border-radius: 6px; padding: 8px 12px; font-size: 13px; }
  .killer { display: flex; align-items: center; gap: 8px; }
  .killer img { width: 34px; height: 34px; border-radius: 4px; }
  .chips { display: flex; flex-wrap: wrap; gap: 4px; }
  .chip { font-size: 11px; padding: 2px 7px; border-radius: 10px; background: #252f3b; color: #a8b3ad; cursor: help; }
  .chip.bad { background: rgba(255, 70, 85, 0.15); color: #ff6b76; }
  .chip.good { background: rgba(79, 209, 165, 0.15); color: #4fd1a5; }
  .empty { text-align: center; padding: 40px 20px; }
  .error { color: #ff4655; }
</style>
