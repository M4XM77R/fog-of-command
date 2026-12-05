// The only place that talks to the Tauri backend.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Command, Phase, Plan, Update, View } from "./types";

export const getView = (): Promise<View> => invoke<View>("get_view");

export const issueCommand = (command: Command): Promise<void> =>
  invoke("issue_command", { command });

export const setPaused = (paused: boolean): Promise<void> => invoke("set_paused", { paused });

export const setSpeed = (speed: number): Promise<void> => invoke("set_speed", { speed });

/** Moves between the phases before the mission. Rejects with a `SessionError`. */
export const setPlan = (phase: Phase, plan: Plan): Promise<View> =>
  invoke<View>("set_plan", { phase, plan });

export const startMission = (plan: Plan): Promise<View> => invoke<View>("start_mission", { plan });

export const restart = (): Promise<View> => invoke<View>("restart");

export const onUpdate = (handler: (update: Update) => void): Promise<UnlistenFn> =>
  listen<Update>("sim://update", (event) => handler(event.payload));
