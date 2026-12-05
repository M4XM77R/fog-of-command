// The only place that talks to the Tauri backend.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Command, Update, View } from "./types";

export const getView = (): Promise<View> => invoke<View>("get_view");

export const issueCommand = (command: Command): Promise<void> =>
  invoke("issue_command", { command });

export const setPaused = (paused: boolean): Promise<void> => invoke("set_paused", { paused });

export const onUpdate = (handler: (update: Update) => void): Promise<UnlistenFn> =>
  listen<Update>("sim://update", (event) => handler(event.payload));
