// The only place that talks to the Tauri backend.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  Command,
  MissionEntry,
  Phase,
  Plan,
  Progress,
  ReplayFrame,
  Settings,
  Tick,
  Update,
  View,
} from "./types";

/** The open mission, or `null` in the main menu. */
export const getView = (): Promise<View | null> => invoke<View | null>("get_view");

export const listMissions = (): Promise<MissionEntry[]> => invoke<MissionEntry[]>("list_missions");

/** Opens a mission at its briefing, with a new night. */
export const openMission = (id: string): Promise<View> => invoke<View>("open_mission", { id });

/** Back to the main menu. */
export const closeMission = (): Promise<void> => invoke("close_mission");

export const tutorialContinue = (): Promise<View> => invoke<View>("tutorial_continue");

export const tutorialSkip = (): Promise<View> => invoke<View>("tutorial_skip");

export const getSettings = (): Promise<Settings> => invoke<Settings>("get_settings");

/** Stores the settings; returns them as the backend kept them. */
export const saveSettings = (settings: Settings): Promise<Settings> =>
  invoke<Settings>("save_settings", { settings });

export const getProgress = (): Promise<Progress> => invoke<Progress>("get_progress");

export const markIntroSeen = (): Promise<void> => invoke("mark_intro_seen");

export const quit = (): Promise<void> => invoke("quit");

export const issueCommand = (command: Command): Promise<void> =>
  invoke("issue_command", { command });

export const setPaused = (paused: boolean): Promise<void> => invoke("set_paused", { paused });

export const setSpeed = (speed: number): Promise<void> => invoke("set_speed", { speed });

/** Moves between the phases before the mission. Rejects with a `SessionError`. */
export const setPlan = (phase: Phase, plan: Plan): Promise<View> =>
  invoke<View>("set_plan", { phase, plan });

export const startMission = (plan: Plan): Promise<View> => invoke<View>("start_mission", { plan });

/** Back to the mission: the same night again (`sameSeed`) or a new one. */
export const restart = (sameSeed: boolean): Promise<View> => invoke<View>("restart", { sameSeed });

/** One moment of the finished run, with the truth. Debrief only. */
export const replayFrame = (tick: Tick): Promise<ReplayFrame> => invoke<ReplayFrame>("replay_frame", { tick });

export const onUpdate = (handler: (update: Update) => void): Promise<UnlistenFn> =>
  listen<Update>("sim://update", (event) => handler(event.payload));
