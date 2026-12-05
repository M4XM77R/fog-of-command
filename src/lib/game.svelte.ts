// Reactive copy of what the backend sends, plus the plan draft the player edits
// before the mission. Holds no game rules: the backend checks every plan.
import { getView, issueCommand, onUpdate, restart, setPaused, setPlan, setSpeed, startMission } from "./api";
import { isMuted, play, setMuted, wake } from "./sound";
import type {
  Briefing,
  Command,
  Debrief,
  Phase,
  Plan,
  PlayerPicture,
  RadioEntry,
  ReconMenu,
  Tick,
  View,
} from "./types";

export const SPEEDS = [1, 2, 4];

class Game {
  ready = $state(false);
  /** Last refusal from the backend, shown to the player. */
  error = $state<string | null>(null);
  seed = $state(0);
  phase = $state<Phase>("mission");
  paused = $state(false);
  speed = $state(1);
  time = $state<Tick>(0);
  menu = $state<ReconMenu | null>(null);
  briefing = $state<Briefing | null>(null);
  /** The plan draft. Sent to the backend on every phase change. */
  plan = $state<Plan | null>(null);
  picture = $state<PlayerPicture | null>(null);
  radioLog = $state<RadioEntry[]>([]);
  debrief = $state<Debrief | null>(null);
  muted = $state(isMuted());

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
      if (update.entries.length > 0) {
        this.radioLog.push(...update.entries);
        play(update.entries);
      }
      if (update.phase === "debrief" && this.phase !== "debrief") {
        void this.refresh();
      }
    });
    const view = await getView();
    this.apply(view);
    const seen = new Set(view.radio_log.map((e) => JSON.stringify(e)));
    this.radioLog = [
      ...view.radio_log,
      ...buffered.flat().filter((e) => !seen.has(JSON.stringify(e))),
    ];
    live = true;
    this.ready = true;
    return unlisten;
  }

  private apply(view: View) {
    this.seed = view.seed;
    this.phase = view.phase;
    this.paused = view.paused;
    this.speed = view.speed;
    this.time = view.time;
    this.menu = view.menu;
    this.briefing = view.briefing;
    this.plan = view.plan;
    this.picture = view.picture;
    this.radioLog = view.radio_log;
    this.debrief = view.debrief;
  }

  private async attempt(call: () => Promise<View | void>) {
    try {
      const view = await call();
      if (view) this.apply(view);
      this.error = null;
    } catch (e) {
      this.error = typeof e === "string" ? e : JSON.stringify(e);
    }
  }

  async refresh(): Promise<void> {
    await this.attempt(getView);
  }

  /** Goes to another phase before the mission, sending the plan draft along. */
  async goto(phase: Phase): Promise<void> {
    const plan = this.plan;
    if (!plan) return;
    await this.attempt(() => setPlan(phase, $state.snapshot(plan)));
  }

  async start(): Promise<void> {
    const plan = this.plan;
    if (!plan) return;
    await this.attempt(() => startMission($state.snapshot(plan)));
  }

  /** Back to the mission: the same night again or a new one. */
  async restart(sameSeed: boolean): Promise<void> {
    await this.attempt(() => restart(sameSeed));
  }

  async send(command: Command): Promise<void> {
    wake();
    await this.attempt(() => issueCommand(command));
  }

  toggleMute(): void {
    wake();
    this.muted = !this.muted;
    setMuted(this.muted);
  }

  async togglePause(): Promise<void> {
    const paused = !this.paused;
    await setPaused(paused);
    this.paused = paused;
  }

  async setSpeed(speed: number): Promise<void> {
    await this.attempt(() => setSpeed(speed));
    if (this.error === null) this.speed = speed;
  }

  /** One step faster (`up`) or slower along `SPEEDS`. */
  async shiftSpeed(up: boolean): Promise<void> {
    const i = SPEEDS.indexOf(this.speed) + (up ? 1 : -1);
    if (i >= 0 && i < SPEEDS.length) await this.setSpeed(SPEEDS[i]);
  }
}

export const game = new Game();
