// Auto-update through GitHub releases (see .github/workflows/release.yml).
// Checks on start and every few hours; installing is always the user's click, so an
// update never restarts the app in the middle of a match.
import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

const CHECK_EVERY_MS = 4 * 60 * 60 * 1000;

class Updater {
  current = $state<string | null>(null);
  available = $state<Update | null>(null);
  checking = $state(false);
  installing = $state(false);
  /** 0–100 while downloading, null when the size is unknown. */
  progress = $state<number | null>(null);
  lastChecked = $state<Date | null>(null);
  error = $state<string | null>(null);
  dismissed = $state(false);
  #timer: ReturnType<typeof setInterval> | null = null;

  get enabled() {
    return !!(window as any).__TAURI_INTERNALS__?.invoke && !import.meta.env.DEV;
  }

  start() {
    if (!(window as any).__TAURI_INTERNALS__?.invoke) return;
    getVersion().then((v) => (this.current = v));
    if (!this.enabled || this.#timer) return;
    this.check();
    this.#timer = setInterval(() => this.check(), CHECK_EVERY_MS);
  }

  /** Returns true when an update is available. */
  async check(): Promise<boolean> {
    if (this.checking || this.installing) return !!this.available;
    this.checking = true;
    this.error = null;
    try {
      const u = await check();
      if (u && u.version !== this.available?.version) this.dismissed = false;
      this.available = u;
      return !!u;
    } catch (e) {
      this.error = String(e);
      return false;
    } finally {
      this.lastChecked = new Date();
      this.checking = false;
    }
  }

  async install() {
    const u = this.available;
    if (!u || this.installing) return;
    this.installing = true;
    this.error = null;
    this.progress = 0;
    let total = 0;
    let done = 0;
    try {
      await u.downloadAndInstall((e) => {
        if (e.event === "Started") total = e.data.contentLength ?? 0;
        else if (e.event === "Progress") {
          done += e.data.chunkLength;
          this.progress = total ? Math.min(100, Math.round((done * 100) / total)) : null;
        } else if (e.event === "Finished") this.progress = 100;
      });
      // On Windows the installer usually closes the app itself; relaunch covers the rest.
      await relaunch();
    } catch (e) {
      this.error = String(e);
      this.installing = false;
      this.progress = null;
    }
  }
}

export const updater = new Updater();
