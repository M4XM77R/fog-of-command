// Mirrors the JSON of `crates/sim` and `src-tauri`. The shape is pinned by the
// test `json_shape_matches_the_ui_types` in `crates/sim/src/picture.rs`.

/** One tick is 100 ms of game time. */
export type Tick = number;

/** Millimetres. North is +y. */
export interface Pos {
  x: number;
  y: number;
}

export interface Waypoint {
  name: string;
  pos: Pos;
}

export type CommandKind = "halt" | "resume" | "set_route";

export type Command =
  | { type: "halt" }
  | { type: "resume" }
  | { type: "set_route"; data: Waypoint[] };

export type ReportKind =
  | { type: "acknowledged"; data: CommandKind }
  | { type: "waypoint_reached"; data: { waypoint: string; pos: Pos } }
  | { type: "position"; data: Pos }
  | { type: "route_complete" };

export type RadioEntry =
  | { type: "order"; tick: Tick; command: Command }
  | { type: "report"; tick: Tick; kind: ReportKind };

export type ReportedStatus = "moving" | "halted" | "route_complete";

export interface Briefing {
  mission: string;
  callsign: string;
  start: Pos;
  route: Waypoint[];
  position_report_interval: Tick;
}

export interface PositionFix {
  tick: Tick;
  pos: Pos;
}

export interface PlayerPicture {
  briefing: Briefing;
  ordered_route: Waypoint[];
  /** Part of `ordered_route` not yet reported as reached. */
  remaining_route: Waypoint[];
  last_position: PositionFix | null;
  reached: string[];
  status: ReportedStatus;
}

/** Full state, from the `get_view` command. */
export interface View {
  seed: number;
  time: Tick;
  paused: boolean;
  picture: PlayerPicture;
  radio_log: RadioEntry[];
}

/** One tick, from the `sim://update` event. */
export interface Update {
  time: Tick;
  picture: PlayerPicture;
  entries: RadioEntry[];
}
