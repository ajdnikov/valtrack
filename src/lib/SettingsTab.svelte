<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import type { SettingsView } from "./types";

  let view = $state<SettingsView | null>(null);
  let moveExisting = $state(true);
  let busy = $state(false);
  let message = $state<string | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    invoke<SettingsView>("get_settings").then((v) => (view = v)).catch((e) => (error = String(e)));
  });

  async function run(fn: () => Promise<SettingsView>, ok: string) {
    busy = true;
    error = null;
    message = null;
    try {
      view = await fn();
      message = ok;
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function chooseFolder() {
    const picked = await open({ directory: true, title: "Where should ValTrack save your matches?" });
    if (typeof picked !== "string") return;
    await run(
      () => invoke<SettingsView>("set_data_dir", { path: picked, moveExisting }),
      moveExisting ? "Folder changed and your saved matches were moved." : "Folder changed.",
    );
  }

  const resetFolder = () =>
    run(() => invoke<SettingsView>("set_data_dir", { path: null, moveExisting }), "Back to the default folder.");
  const setAutostart = (enabled: boolean) =>
    run(() => invoke<SettingsView>("set_autostart", { enabled }), enabled ? "ValTrack will start with Windows." : "ValTrack won't start with Windows.");
  const setTray = (start_minimized: boolean, close_to_tray: boolean) =>
    run(() => invoke<SettingsView>("set_tray_options", { startMinimized: start_minimized, closeToTray: close_to_tray }), "Saved.");
</script>

{#if view}
  <section class="panel">
    <h2>Saved matches</h2>
    <p class="muted">Every match you play is saved here: a small database plus Riot's full match data.</p>
    <div class="path">{view.data_dir}</div>
    <div class="row">
      <button onclick={chooseFolder} disabled={busy}>Change folder…</button>
      <button class="ghost" onclick={() => invoke("open_data_dir")}>Open folder</button>
      {#if view.settings.data_dir}<button class="ghost" onclick={resetFolder} disabled={busy}>Use default folder</button>{/if}
    </div>
    <label class="check"><input type="checkbox" bind:checked={moveExisting} /> Move my saved matches to the new folder</label>
    {#if view.settings.data_dir}<p class="sub">Default folder: {view.default_data_dir}</p>{/if}
  </section>

  <section class="panel">
    <h2>Startup & tray</h2>
    <label class="check">
      <input type="checkbox" checked={view.autostart} disabled={busy} onchange={(e) => setAutostart((e.currentTarget as HTMLInputElement).checked)} />
      Start ValTrack with Windows
    </label>
    <label class="check">
      <input type="checkbox" checked={view.settings.start_minimized} disabled={busy}
        onchange={(e) => setTray((e.currentTarget as HTMLInputElement).checked, view!.settings.close_to_tray)} />
      Start minimized to the tray (when started with Windows)
    </label>
    <label class="check">
      <input type="checkbox" checked={view.settings.close_to_tray} disabled={busy}
        onchange={(e) => setTray(view!.settings.start_minimized, (e.currentTarget as HTMLInputElement).checked)} />
      Closing the window keeps ValTrack running in the tray (so matches keep saving)
    </label>
    <p class="sub">Click the tray icon to open the window; right-click it to quit.</p>
    <div class="row"><button class="ghost danger" onclick={() => invoke("quit_app")}>Quit ValTrack</button></div>
  </section>

  {#if message}<p class="ok">{message}</p>{/if}
  {#if error}<p class="error">{error}</p>{/if}
{:else if error}
  <p class="error">{error}</p>
{/if}

<style>
  .panel { background: #1a222c; border-radius: 8px; padding: 16px 20px; margin-bottom: 14px; max-width: 760px; }
  h2 { margin: 0 0 6px; font-size: 16px; }
  .muted { color: #a8b3ad; margin: 0 0 10px; font-size: 13px; }
  .sub { color: #7c8a83; font-size: 12px; margin: 8px 0 0; }
  .path { font-family: Consolas, monospace; font-size: 13px; background: #0f1923; border: 1px solid #2c3744; border-radius: 4px; padding: 8px 10px; margin-bottom: 10px; word-break: break-all; }
  .row { display: flex; gap: 8px; margin: 6px 0 10px; }
  button { background: #ff4655; color: #fff; border: none; border-radius: 4px; padding: 7px 14px; font: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
  button:disabled { opacity: 0.5; cursor: default; }
  .ghost { background: rgba(255, 255, 255, 0.06); color: #ece8e1; border: 1px solid #2c3744; font-weight: 400; }
  .danger { color: #ff6b76; }
  .check { display: flex; align-items: center; gap: 8px; font-size: 14px; margin: 8px 0; cursor: pointer; }
  .ok { color: #4fd1a5; }
  .error { color: #ff4655; }
</style>
