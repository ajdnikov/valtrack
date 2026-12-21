<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { assets } from "$lib/assets.svelte";
  import DeathsTab from "$lib/DeathsTab.svelte";
  import DuelsTab from "$lib/DuelsTab.svelte";
  import HistoryTab from "$lib/HistoryTab.svelte";
  import LiveTab from "$lib/LiveTab.svelte";
  import LiveWindow from "$lib/LiveWindow.svelte";
  import MapTab from "$lib/MapTab.svelte";
  import { matchState } from "$lib/match.svelte";
  import ProfilePanel from "$lib/ProfilePanel.svelte";
  import SettingsTab from "$lib/SettingsTab.svelte";
  import type { LiveMatch, SaveStatus, Status } from "$lib/types";
  import { updater } from "$lib/updater.svelte";

  const phaseLabel: Record<Status["phase"], string> = {
    ClientClosed: "Riot Client not running",
    ClientOnly: "Valorant not running",
    Menus: "In menus",
    Pregame: "Agent select",
    InGame: "In match",
    Unknown: "Connecting…",
  };

  const tabs = [
    { id: "live", label: "Live" },
    { id: "history", label: "History" },
    { id: "duels", label: "Duels" },
    { id: "map", label: "Map review" },
    { id: "deaths", label: "Why I died" },
    { id: "settings", label: "Settings" },
  ];

  let tab = $state("live");
  let status = $state<Status | null>(null);
  let live = $state<LiveMatch | null>(null);
  let profilePuuid = $state<string | null>(null);
  let saveStatus = $state<SaveStatus | null>(null);
  let matchesVersion = $state(0);
  // The same page serves the main window and the live match window.
  let isLiveWindow = $state(false);

  async function connect() {
    // Plain browser in dev: preview the UI with sample data.
    if (import.meta.env.DEV && !(window as any).__TAURI_INTERNALS__?.invoke) {
      (await import("$lib/dev-mock")).installMock();
    }
    isLiveWindow = getCurrentWindow().label === "live";
    if (!isLiveWindow) updater.start();
    invoke<Status>("get_status").then((s) => (status = s));
    invoke<LiveMatch | null>("get_live").then((m) => (live = m));
    invoke<SaveStatus>("get_save_status").then((s) => (saveStatus = s));
    return [
      listen<Status>("status", (e) => (status = e.payload)),
      listen<LiveMatch | null>("live", (e) => (live = e.payload)),
      listen<SaveStatus>("save-status", (e) => (saveStatus = e.payload)),
      listen<number>("matches-changed", (e) => {
        matchesVersion = e.payload;
        matchState.refresh();
      }),
    ];
  }

  function openMatch(id: string) {
    matchState.select(id);
    tab = "duels";
  }

  onMount(() => {
    assets.load();
    const subs = connect();
    subs.then(() => matchState.refresh());
    return () => subs.then((list) => list.forEach((s) => s.then((f) => f())));
  });
</script>

{#if isLiveWindow}
  <LiveWindow {status} {live} version={matchesVersion} />
{:else}
<div class="app">
  {#if updater.available && !updater.dismissed}
    <div class="update-bar">
      {#if updater.installing}
        Installing ValTrack {updater.available.version}{updater.progress != null ? ` · ${updater.progress}%` : "…"} The app restarts when it's done.
      {:else}
        <span>ValTrack {updater.available.version} is available.</span>
        <button class="update-btn" onclick={() => updater.install()}>Update and restart</button>
        <button class="update-later" onclick={() => (updater.dismissed = true)}>Later</button>
      {/if}
      {#if updater.error}<span class="update-error">{updater.error}</span>{/if}
    </div>
  {/if}
  <nav>
    <div class="brand">VAL<span>TRACK</span></div>
    {#each tabs as t}
      <button class={["tab", { active: tab === t.id }]} onclick={() => (tab = t.id)}>{t.label}</button>
    {/each}
    <div class="spacer"></div>
    <div class="status" title={status?.error ?? ""}>
      <span class="dot dot-{status?.phase ?? 'Unknown'}"></span>
      {status ? phaseLabel[status.phase] : "Connecting…"}
      {#if status?.me}
        {const me = $derived(status.me)}
        <button class="me" onclick={() => (profilePuuid = me.puuid)} title="Open your profile">
          {me.game_name}#{me.tag_line}
        </button>
      {/if}
    </div>
  </nav>

  <main>
    {#if tab === "live"}
      <LiveTab {status} {live} onopenprofile={(id) => (profilePuuid = id)} />
    {:else if tab === "history"}
      <HistoryTab {saveStatus} version={matchesVersion} onopenmatch={openMatch} />
    {:else if tab === "duels"}
      <DuelsTab />
    {:else if tab === "map"}
      <MapTab />
    {:else if tab === "deaths"}
      <DeathsTab version={matchesVersion} />
    {:else if tab === "settings"}
      <SettingsTab />
    {/if}
  </main>
  {#if profilePuuid}
    <ProfilePanel puuid={profilePuuid} onclose={() => (profilePuuid = null)} />
  {/if}
</div>
{/if}

<style>
  :global(body) {
    margin: 0;
    background: #0f1923;
    color: #ece8e1;
    font-family: "Segoe UI", system-ui, sans-serif;
    font-size: 14px;
  }
  :global(*) { box-sizing: border-box; }
  .app { display: flex; flex-direction: column; height: 100vh; }
  nav {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 16px;
    height: 52px;
    background: #141d27;
    border-bottom: 1px solid #252f3b;
    flex-shrink: 0;
  }
  .brand { font-weight: 800; font-size: 18px; letter-spacing: 1px; margin-right: 20px; }
  .brand span { color: #ff4655; }
  .tab {
    background: none;
    border: none;
    color: #a8b3ad;
    font: inherit;
    font-weight: 600;
    padding: 16px 12px;
    cursor: pointer;
    border-bottom: 2px solid transparent;
  }
  .tab:hover:not(:disabled) { color: #ece8e1; }
  .tab.active { color: #ece8e1; border-bottom-color: #ff4655; }
  .spacer { flex: 1; }
  .status { display: flex; align-items: center; gap: 8px; color: #a8b3ad; font-size: 13px; }
  .me { background: none; border: none; font: inherit; color: #7c8a83; cursor: pointer; padding: 0; }
  .me:hover { color: #ece8e1; text-decoration: underline; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: #56625c; }
  .dot-Menus { background: #4fd1a5; }
  .dot-Pregame { background: #f5c542; }
  .dot-InGame { background: #ff4655; }
  main { flex: 1; overflow-y: auto; padding: 20px; }
  .update-bar {
    display: flex; align-items: center; gap: 12px; padding: 7px 16px; flex-shrink: 0;
    background: #f5c542; color: #0f1923; font-size: 13px; font-weight: 600;
  }
  .update-btn { background: #0f1923; color: #f5c542; border: none; border-radius: 4px; padding: 4px 12px; font: inherit; cursor: pointer; }
  .update-later { background: none; border: none; color: #0f1923; font: inherit; font-weight: 400; text-decoration: underline; cursor: pointer; }
  .update-error { color: #8a1c25; font-weight: 400; }
</style>
