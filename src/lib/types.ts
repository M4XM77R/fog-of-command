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

export type Reliability = "confirmed" | "probable" | "unclear";

export type Source = { type: "informant" } | { type: "squad"; callsign: string };

export type ReportKind =
  | { type: "acknowledged"; data: CommandKind }
  | { type: "waypoint_reached"; data: { waypoint: string; pos: Pos } }
  | { type: "position"; data: Pos }
  | { type: "route_complete" }
  | {
      type: "contact";
      data: { contact: number; pos: Pos; strength: number | null; reliability: Reliability };
    }
  | { type: "contact_lost"; data: { contact: number } };

/** `tick`: when the squad sent it (and saw what it reports). `received`: when Control got it. */
export type RadioEntry =
  | { type: "order"; tick: Tick; command: Command }
  | { type: "report"; tick: Tick; received: Tick; kind: ReportKind };

/** An enemy contact on the map. Intel and sightings are never merged. */
export interface ContactEntry {
  /** `INF1`, ... for intel, `C1`, ... for sightings. */
  id: string;
  source: Source;
  pos: Pos;
  strength: number | null;
  reliability: Reliability;
  /** How far off `pos` may be, in mm. */
  uncertainty: number;
  /** Ticks from mission start. Negative: before the mission. */
  observed: number;
  received: Tick;
  /** Tick the squad lost sight of it, if it did. */
  lost: Tick | null;
}

export type ReportedStatus = "moving" | "halted" | "route_complete";

export interface Briefing {
  mission: string;
  callsign: string;
  start: Pos;
  route: Waypoint[];
  position_report_interval: Tick;
  intel: ContactEntry[];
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
  /** Briefing intel first, then sightings in the order first reported. */
  contacts: ContactEntry[];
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
