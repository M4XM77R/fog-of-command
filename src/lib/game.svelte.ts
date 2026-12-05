// Reactive copy of what the backend sends. Holds no game rules.
import { getView, onUpdate, setPaused } from "./api";
import type { PlayerPicture, RadioEntry, Tick } from "./types";

class Game {
  ready = $state(false);
  seed = $state(0);
  time = $state<Tick>(0);
  paused = $state(false);
  picture = $state<PlayerPicture | null>(null);
  radioLog = $state<RadioEntry[]>([]);

  async connect(): Promise<() => void> {
    // Listen first so that no update between the two calls is lost.
    const buffered: RadioEntry[][] = [];
    let live = false;
    const unlisten = await onUpdate((update) => {
      if (!live) {
        buffered.push(update.entries);
        return;
      }
      this.time = update.time;
      this.picture = update.picture;
      if (update.entries.length > 0) this.radioLog.push(...update.entries);
    });
    const view = await getView();
    this.seed = view.seed;
    this.time = view.time;
    this.paused = view.paused;
    this.picture = view.picture;
    const seen = new Set(view.radio_log.map((e) => JSON.stringify(e)));
    this.radioLog = [
      ...view.radio_log,
      ...buffered.flat().filter((e) => !seen.has(JSON.stringify(e))),
    ];
    live = true;
    this.ready = true;
    return unlisten;
  }

  async togglePause(): Promise<void> {
    const paused = !this.paused;
    await setPaused(paused);
    this.paused = paused;
  }
}

export const game = new Game();
