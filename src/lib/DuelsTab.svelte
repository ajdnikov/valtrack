<script lang="ts">
  import { assets, killCause, roundTime } from "./assets.svelte";
  import MatchPicker from "./MatchPicker.svelte";
  import { matchState, playerLabel } from "./match.svelte";

  let a = $derived(matchState.analysis);
  let allies = $derived(a?.players.filter((p) => p.team === a?.my_team) ?? []);
  let enemies = $derived(a?.players.filter((p) => p.team !== a?.my_team) ?? []);
  let totals = $derived.by(() => {
    const d = a?.duels ?? [];
    return {
      won: d.reduce((s, x) => s + x.kills, 0),
      lost: d.reduce((s, x) => s + x.deaths, 0),
      openWon: d.reduce((s, x) => s + x.opening_kills, 0),
      openLost: d.reduce((s, x) => s + x.opening_deaths, 0),
    };
  });

  const fmt = (v: number | null | undefined, d = 0) => (v == null ? "—" : v.toFixed(d));
  const verdict = (k: number, d: number) => (k > d ? "won" : k < d ? "lost" : "even");
</script>

<MatchPicker />

{#if matchState.saved.length === 0}
  <div class="empty"><h2>No saved matches yet</h2><p class="muted">Play a match (or open the History tab) and your matches will show up here.</p></div>
{:else if a}
  <section class="summary">
    <div class="tile"><div class="label">1v1s won</div><div class={["big", { good: totals.won > totals.lost, bad: totals.won < totals.lost }]}>{totals.won} – {totals.lost}</div></div>
    <div class="tile"><div class="label">Opening duels</div><div class={["big", { good: totals.openWon > totals.openLost, bad: totals.openWon < totals.openLost }]}>{totals.openWon} – {totals.openLost}</div><div class="sub">first kill of the round</div></div>
    <div class="tile"><div class="label">Damage dealt / taken</div><div class="big">{a.duels.reduce((s, x) => s + x.damage_dealt, 0)} / {a.duels.reduce((s, x) => s + x.damage_taken, 0)}</div></div>
  </section>

  <h3>Your 1v1s</h3>
  <section class="duels">
    {#each a.duels as d (d.enemy)}
      {const agent = $derived(assets.agent(d.agent_id))}
      {const v = $derived(verdict(d.kills, d.deaths))}
      <article class="duel {v}">
        <header>
          {#if agent}<img src={agent.displayIconSmall} alt="" />{/if}
          <div class="who">
            <div class="strong">{playerLabel(a, d.enemy)}</div>
            <div class="sub">{v === "won" ? "You won this matchup" : v === "lost" ? "You lost this matchup" : "Even matchup"}</div>
          </div>
          <div class="kd"><span class="good">{d.kills}</span><span class="sep">–</span><span class="bad">{d.deaths}</span></div>
        </header>
        <div class="bar">
          <span class="bar-won" style:flex={d.kills || 0.001}></span>
          <span class="bar-lost" style:flex={d.deaths || 0.001}></span>
        </div>
        <dl>
          <dt>Damage dealt</dt><dd>{d.damage_dealt}</dd>
          <dt>Damage taken</dt><dd>{d.damage_taken}</dd>
          <dt>Your HS% on them</dt><dd>{d.hits ? `${Math.round((d.headshots * 100) / d.hits)}%` : "—"}</dd>
          <dt>Opening duels</dt><dd>{d.opening_kills} – {d.opening_deaths}</dd>
        </dl>
        {#if d.events.length}
          <ul class="events">
            {#each d.events as e (e.round + "-" + e.time_ms)}
              <li class={e.won ? "w" : "l"} title={`${e.won ? "You killed them" : "They killed you"} with ${killCause(e.weapon, e.damage_type)} at ${roundTime(e.time_ms)}${e.opening ? " (opening duel)" : ""}`}>
                R{e.round + 1} {e.won ? "✓" : "✗"} {killCause(e.weapon, e.damage_type)}{e.opening ? " ·1st" : ""}
              </li>
            {/each}
          </ul>
        {:else}
          <p class="sub">You never fought this player directly.</p>
        {/if}
      </article>
    {/each}
  </section>

  {#each [{ title: "Your team", rows: allies, cls: "ally" }, { title: "Enemy team", rows: enemies, cls: "enemy" }] as t}
    <section class="team {t.cls}">
      <h2>{t.title}</h2>
      <table>
        <thead><tr><th>Player</th><th class="num">ACS</th><th class="num">K</th><th class="num">D</th><th class="num">A</th><th class="num">K/D</th><th class="num">HS%</th><th class="num">DMG</th><th class="num">FK</th><th class="num">FD</th></tr></thead>
        <tbody>
          {#each t.rows as p (p.puuid)}
            {const agent = $derived(assets.agent(p.agent_id))}
            <tr class={{ me: p.is_me }}>
              <td class="player">
                {#if agent}<img src={agent.displayIconSmall} alt="" />{/if}
                <span class={{ strong: p.in_my_party }}>{playerLabel(a, p.puuid)}</span>
              </td>
              <td class="num">{fmt(p.acs)}</td>
              <td class="num">{p.kills}</td>
              <td class="num">{p.deaths}</td>
              <td class="num">{p.assists}</td>
              <td class="num">{(p.kills / Math.max(1, p.deaths)).toFixed(2)}</td>
              <td class="num">{p.hs_pct == null ? "—" : `${fmt(p.hs_pct)}%`}</td>
              <td class="num">{p.damage}</td>
              <td class="num">{p.first_kills}</td>
              <td class="num">{p.first_deaths}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/each}
  <p class="footnote">Only you and your party are named; finished matches don't say who hides their name, so other players are shown by agent.</p>
{/if}

<style>
  .summary { display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; margin-bottom: 8px; }
  .tile { background: #1a222c; border-radius: 6px; padding: 12px 14px; }
  .label { font-size: 11px; text-transform: uppercase; color: #7c8a83; margin-bottom: 4px; }
  .big { font-size: 22px; font-weight: 700; font-variant-numeric: tabular-nums; }
  .sub { font-size: 11px; color: #7c8a83; }
  .strong { font-weight: 600; }
  .muted { color: #7c8a83; }
  .good { color: #4fd1a5; }
  .bad { color: #ff6b76; }
  h3 { font-size: 12px; text-transform: uppercase; letter-spacing: 1px; color: #7c8a83; margin: 20px 0 10px; }

  .duels { display: grid; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); gap: 10px; }
  .duel { background: #1a222c; border-radius: 8px; padding: 12px 14px; border-top: 3px solid #56625c; }
  .duel.won { border-top-color: #4fd1a5; }
  .duel.lost { border-top-color: #ff4655; }
  .duel header { display: flex; align-items: center; gap: 10px; }
  .duel header img { width: 40px; height: 40px; border-radius: 4px; }
  .who { flex: 1; }
  .kd { font-size: 26px; font-weight: 800; font-variant-numeric: tabular-nums; }
  .sep { color: #56625c; margin: 0 4px; }
  .bar { display: flex; height: 4px; border-radius: 2px; overflow: hidden; margin: 10px 0; background: #252f3b; }
  .bar-won { background: #4fd1a5; }
  .bar-lost { background: #ff4655; }
  dl { display: grid; grid-template-columns: 1fr auto; gap: 3px 12px; margin: 0 0 8px; font-size: 12px; }
  dt { color: #7c8a83; }
  dd { margin: 0; text-align: right; font-variant-numeric: tabular-nums; }
  .events { list-style: none; padding: 0; margin: 0; display: flex; flex-wrap: wrap; gap: 4px; }
  .events li { font-size: 11px; padding: 2px 6px; border-radius: 3px; white-space: nowrap; }
  .events li.w { background: rgba(79, 209, 165, 0.15); color: #4fd1a5; }
  .events li.l { background: rgba(255, 70, 85, 0.15); color: #ff6b76; }

  .team { background: #1a222c; border-radius: 8px; margin-top: 16px; overflow: hidden; }
  .team h2 { margin: 0; padding: 10px 16px; font-size: 13px; text-transform: uppercase; letter-spacing: 1px; }
  .team.ally h2 { color: #4fd1a5; border-bottom: 2px solid #4fd1a5; }
  .team.enemy h2 { color: #ff4655; border-bottom: 2px solid #ff4655; }
  table { width: 100%; border-collapse: collapse; }
  th { text-align: left; font-size: 11px; color: #7c8a83; font-weight: 600; text-transform: uppercase; padding: 8px 12px; }
  td { padding: 6px 12px; border-top: 1px solid #252f3b; font-size: 13px; }
  tr.me td { background: rgba(245, 197, 66, 0.06); }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .player { display: flex; align-items: center; gap: 8px; }
  .player img { width: 26px; height: 26px; border-radius: 3px; }
  .footnote { color: #7c8a83; font-size: 12px; }
  .empty { text-align: center; padding: 60px 20px; }
</style>
