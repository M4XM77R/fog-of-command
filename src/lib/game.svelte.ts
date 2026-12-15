// Reactive copy of what the backend sends, plus the plan draft the player edits
// before the mission and which menu screen is open. Holds no game rules: the
// backend checks every plan and runs the training.
import {
  buildFacility,
  closeMission,
  getCampaign,
  launchBattle,
  launchOperation,
  attack,
  disbandGroup,
  endDay,
  formGroup,
  moveGroup,
  newCampaign,
  recruitUnit,
  getProgress,
  getSettings,
  getView,
  issueCommand,
  listMissions,
  markIntroSeen,
  onUpdate,
  openMission,
  restart,
  saveSettings,
  setPaused,
  setPlan,
  setSpeed,
  startMission,
  tutorialContinue,
  tutorialSkip,
} from "./api";
import { setMissionKey } from "./i18n";
import { configure, play, wake } from "./sound";
import type {
  Briefing,
  CampaignError,
  CampaignView,
  Cell,
  Difficulty,
  Facility,
  UnitClass,
  Command,
  Debrief,
  MissionEntry,
  Phase,
  Plan,
  PlayerPicture,
  Progress,
  RadioEntry,
  ReconMenu,
  Settings,
  Tick,
  TutorialView,
  View,
} from "./types";

export const SPEEDS = [1, 2, 4];

/** The screens outside a mission. `mission` is the mission with its six phases. */
export type Screen = "title" | "intro" | "operations" | "settings" | "controls" | "base" | "mission";

/** Id of a generated campaign operation (as the backend names it). */
export const OPERATION = "operation";

class Game {
  ready = $state(false);
  /** Last refusal from the backend, shown to the player. */
  error = $state<string | null>(null);
  screen = $state<Screen>("title");
  /** Where "back" leads from the intro, settings and controls. */
  returnTo = $state<Screen>("title");
  missions = $state<MissionEntry[]>([]);
  settings = $state<Settings | null>(null);
  progress = $state<Progress | null>(null);
  /** Pause menu (Esc) and help (F1) over the mission. */
  menuOpen = $state(false);
  helpOpen = $state(false);

  missionId = $state<string | null>(null);
  nextMission = $state<string | null>(null);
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
  tutorial = $state<TutorialView | null>(null);
  /** The running campaign (M8), or `null`. */
  campaign = $state<CampaignView | null>(null);
  /** Last refusal on the base screen. */
  campaignError = $state<CampaignError | null>(null);

  /** The open mission is a campaign operation. */
  get isOperation(): boolean {
    return this.missionId === OPERATION;
  }

  get muted(): boolean {
    return !(this.settings?.sound ?? true);
  }

  async connect(): Promise<() => void> {
    // Listen first so that no update between the calls is lost.
    const buffered: RadioEntry[][] = [];
    let live = false;
    const unlisten = await onUpdate((update) => {
      if (!live) {
        buffered.push(update.entries);
        return;
      }
      this.time = update.time;
      this.picture = update.picture;
      this.tutorial = update.tutorial;
      if (update.entries.length > 0) {
        this.radioLog.push(...update.entries);
        play(update.entries);
      }
      if (update.phase === "debrief" && this.phase !== "debrief") {
        void this.refresh().then(() => this.loadProgress());
      }
    });
    const [settings, progress, missions, view, campaign] = await Promise.all([
      getSettings(),
      getProgress(),
      listMissions(),
      getView(),
      getCampaign(),
    ]);
    this.campaign = campaign;
    this.settings = settings;
    configure(settings.sound, settings.volume);
    this.progress = progress;
    this.missions = missions;
    if (view) {
      // Started with FOG_MISSION: straight into the mission.
      this.apply(view);
      const seen = new Set(view.radio_log.map((e) => JSON.stringify(e)));
      this.radioLog = [
        ...view.radio_log,
        ...buffered.flat().filter((e) => !seen.has(JSON.stringify(e))),
      ];
      this.screen = "mission";
    } else {
      this.screen = progress.intro_seen ? "title" : "intro";
    }
    live = true;
    this.ready = true;
    return unlisten;
  }

  private apply(view: View) {
    this.missionId = view.mission_id;
    this.nextMission = view.next_mission;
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
    this.tutorial = view.tutorial;
    setMissionKey(view.briefing.text_key);
  }

  private async attempt(call: () => Promise<View | void | null>) {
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

  async loadProgress(): Promise<void> {
    this.progress = await getProgress();
  }

  /** Opens a menu screen. Settings, controls and intro remember where they came from. */
  show(screen: Screen): void {
    if (screen === "settings" || screen === "controls" || screen === "intro") {
      this.returnTo = this.screen === "mission" ? "mission" : "title";
    }
    this.error = null;
    this.screen = screen;
  }

  /** Back from settings, controls or intro. */
  back(): void {
    this.screen = this.returnTo;
  }

  async introSeen(): Promise<void> {
    if (this.progress && !this.progress.intro_seen) {
      await markIntroSeen();
      this.progress.intro_seen = true;
    }
  }

  /** Opens a mission at its briefing. */
  async open(id: string): Promise<void> {
    this.menuOpen = false;
    this.helpOpen = false;
    await this.attempt(() => openMission(id));
    if (this.error === null) this.screen = "mission";
  }

  /** Leaves the mission for the main menu (an operation: for the base). */
  async toMenu(): Promise<void> {
    const toBase = this.isOperation;
    this.menuOpen = false;
    this.helpOpen = false;
    await closeMission();
    this.missionId = null;
    this.picture = null;
    this.debrief = null;
    this.tutorial = null;
    this.radioLog = [];
    this.error = null;
    setMissionKey(null);
    await this.loadProgress();
    if (toBase) {
      this.campaign = await getCampaign();
      this.screen = "base";
    } else {
      this.screen = "title";
    }
  }

  // ---- Campaign (M8) ----

  private async campaignCall(call: () => Promise<CampaignView>): Promise<boolean> {
    try {
      this.campaign = await call();
      this.campaignError = null;
      return true;
    } catch (e) {
      const bridge = e as { type?: string; error?: CampaignError };
      if (bridge?.type === "campaign" && bridge.error) this.campaignError = bridge.error;
      else this.error = typeof e === "string" ? e : JSON.stringify(e);
      return false;
    }
  }

  /** The base screen, with a fresh copy of the campaign. */
  async openBase(): Promise<void> {
    this.campaign = await getCampaign();
    this.campaignError = null;
    this.error = null;
    this.screen = "base";
  }

  async newCampaign(difficulty: Difficulty): Promise<void> {
    if (await this.campaignCall(() => newCampaign(difficulty))) this.screen = "base";
  }

  async formGroup(units: string[]): Promise<boolean> {
    return this.campaignCall(() => formGroup(units));
  }

  async disbandGroup(group: number): Promise<boolean> {
    return this.campaignCall(() => disbandGroup(group));
  }

  async moveGroup(group: number, to: Cell): Promise<boolean> {
    return this.campaignCall(() => moveGroup(group, to));
  }

  async attack(group: number, target: Cell): Promise<boolean> {
    return this.campaignCall(() => attack(group, target));
  }

  async endDay(): Promise<boolean> {
    return this.campaignCall(endDay);
  }

  async build(facility: Facility): Promise<boolean> {
    return this.campaignCall(() => buildFacility(facility));
  }

  async recruit(unitClass: UnitClass): Promise<boolean> {
    return this.campaignCall(() => recruitUnit(unitClass));
  }

  /** Generates the operation and opens its briefing. */
  async launch(group: number, outpost: number): Promise<void> {
    return this.openCampaignMission(() => launchOperation(group, outpost));
  }

  /** Generates a commanded battle (M10) and opens its briefing. */
  async battle(group: number, target: Cell): Promise<void> {
    return this.openCampaignMission(() => launchBattle(group, target));
  }

  private async openCampaignMission(load: () => Promise<View>): Promise<void> {
    this.menuOpen = false;
    this.helpOpen = false;
    try {
      this.apply(await load());
      this.campaignError = null;
      this.error = null;
      this.screen = "mission";
    } catch (e) {
      const bridge = e as { type?: string; error?: CampaignError };
      if (bridge?.type === "campaign" && bridge.error) this.campaignError = bridge.error;
      else this.error = typeof e === "string" ? e : JSON.stringify(e);
    }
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
    this.menuOpen = false;
    await this.attempt(() => restart(sameSeed));
  }

  async send(command: Command): Promise<void> {
    wake();
    await this.attempt(() => issueCommand(command));
  }

  async continueTutorial(): Promise<void> {
    await this.attempt(tutorialContinue);
  }

  async skipTutorial(): Promise<void> {
    await this.attempt(tutorialSkip);
  }

  /** Changes some settings and stores them. */
  async changeSettings(change: Partial<Settings>): Promise<void> {
    if (!this.settings) return;
    const next = { ...$state.snapshot(this.settings), ...change };
    this.settings = next;
    configure(next.sound, next.volume);
    try {
      this.settings = await saveSettings(next);
    } catch (e) {
      this.error = typeof e === "string" ? e : JSON.stringify(e);
    }
  }

  toggleMute(): void {
    wake();
    void this.changeSettings({ sound: this.muted });
  }

  async setPaused(paused: boolean): Promise<void> {
    await setPaused(paused);
    this.paused = paused;
    await this.followTutorial();
  }

  /** Pausing and speed can move the training on while time stands still, when no
   * update comes: fetch the step. */
  private async followTutorial(): Promise<void> {
    if (this.tutorial?.step) await this.refresh();
  }

  async togglePause(): Promise<void> {
    await this.setPaused(!this.paused);
  }

  async setSpeed(speed: number): Promise<void> {
    await this.attempt(() => setSpeed(speed));
    if (this.error === null) this.speed = speed;
    await this.followTutorial();
  }

  /** One step faster (`up`) or slower along `SPEEDS`. */
  async shiftSpeed(up: boolean): Promise<void> {
    const i = SPEEDS.indexOf(this.speed) + (up ? 1 : -1);
    if (i >= 0 && i < SPEEDS.length) await this.setSpeed(SPEEDS[i]);
  }
}

export const game = new Game();
