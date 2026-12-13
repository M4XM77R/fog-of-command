// Update check at start (M9): asks GitHub for a newer signed release once per
// run. Offline or in the browser it quietly finds nothing.
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

class Updates {
  /** A newer version, once found. */
  available = $state<{ version: string; notes: string } | null>(null);
  installing = $state(false);
  failed = $state(false);
  private update: Update | null = null;
  private checked = false;

  async check(): Promise<void> {
    if (this.checked) return;
    this.checked = true;
    try {
      const update = await check();
      if (update) {
        this.update = update;
        this.available = { version: update.version, notes: update.body ?? "" };
      }
    } catch {
      // No network, no release yet, or not running in Tauri: play on.
    }
  }

  /** Downloads, installs and restarts the game. */
  async install(): Promise<void> {
    if (!this.update || this.installing) return;
    this.installing = true;
    this.failed = false;
    try {
      await this.update.downloadAndInstall();
      await relaunch();
    } catch {
      this.failed = true;
      this.installing = false;
    }
  }
}

export const updates = new Updates();
