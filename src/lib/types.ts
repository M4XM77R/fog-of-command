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

export type Codeword = "anchor" | "lantern" | "granite" | "heron" | "abort";
export const PLANNABLE_CODEWORDS: Codeword[] = ["anchor", "lantern", "granite", "heron"];

export type ActionKind = "halt" | "resume" | "set_route" | "secure" | "report";

export type Action =
  | { type: "halt" }
  | { type: "resume" }
  | { type: "set_route"; data: Waypoint[] }
  | { type: "secure"; data: string }
  | { type: "report" };

export type Command =
  | { type: "order"; to: string; action: Action; on: Codeword | null }
  | { type: "codeword"; word: Codeword }
  /** Takes back a call still waiting for the channel. */
  | { type: "withdraw"; call: number };

export interface CodewordOrder {
  codeword: Codeword;
  action: Action;
}

export type Reliability = "confirmed" | "probable" | "unclear";

export type Source = { type: "informant" } | { type: "unit"; callsign: string };

export type Pace = "quiet" | "fast";
export type ContactRule = "hold" | "continue" | "evade";
export type UnitKind = "squad" | "drone" | "post";
export type SecureFailure = "not_in_position" | "outnumbered";

export type ReportKind =
  | { type: "acknowledged"; data: { action: ActionKind; on: Codeword | null } }
  | { type: "codeword_received"; data: Codeword }
  | { type: "waypoint_reached"; data: { waypoint: string; pos: Pos } }
  | { type: "position"; data: Pos }
  | { type: "route_complete" }
  | {
      type: "contact";
      data: { contact: number; pos: Pos; strength: number | null; reliability: Reliability };
    }
  | { type: "contact_lost"; data: { contact: number } }
  | {
      type: "on_contact";
      data: { rule: ContactRule; contact: number; retreat_to: Waypoint | null };
    }
  | { type: "phase_line"; data: { line: string } }
  | {
      type: "building";
      data: {
        building: string;
        persons: number | null;
        armed: boolean | null;
        reliability: Reliability;
      };
    }
  | { type: "compromised" }
  | { type: "objective_secured"; data: { building: string } }
  | { type: "objective_not_found"; data: { building: string } }
  | { type: "secure_failed"; data: { building: string; reason: SecureFailure } }
  | { type: "drone_launched" }
  | { type: "drone_returning" }
  | { type: "drone_landed" }
  | { type: "drone_unavailable" }
  | { type: "say_again" }
  | { type: "confirm_order"; data: { action: ActionKind } }
  | { type: "sitrep"; data: { pos: Pos; moving: boolean; escorting: boolean } }
  | { type: "taking_cover"; data: { contact: number } }
  | { type: "moving_on" }
  | { type: "unreadable" };

/** How the sender sounds (from their stress; the number itself is never sent). */
export type Tone = "calm" | "tense" | "shaken";

/** A part of a report lost to interference. Its value in `kind` is blank. */
export type Gap = "all" | "position" | "strength" | "persons" | "armed" | "name";

export interface Report {
  from: string;
  /** When the unit sent it (and saw what it reports). */
  tick: Tick;
  /** When Control got it. */
  received: Tick;
  kind: ReportKind;
  tone: Tone;
  gaps: Gap[];
}

export type RadioEntry =
  | { type: "order"; tick: Tick; call: number; command: Command }
  | { type: "withdrawn"; tick: Tick; call: number }
  | ({ type: "report" } & Report);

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
  /** Tick the unit lost sight of it, if it did. */
  lost: Tick | null;
}

export interface Area {
  name: string;
  centre: Pos;
  radius: number;
}

export interface PhaseLine {
  name: string;
  from: Pos;
  to: Pos;
}

export interface UnitBrief {
  callsign: string;
  kind: UnitKind;
  start: Pos;
  /** Squads only: how they cope with stress. */
  experience: "veteran" | "regular" | "green" | null;
}

export interface ObjectiveTip {
  id: string;
  building: string;
  reliability: Reliability;
  observed: number;
}

export interface Briefing {
  mission: string;
  text_key: string | null;
  /** 0: no time limit. */
  time_limit: Tick;
  position_report_interval: Tick;
  units: UnitBrief[];
  buildings: Waypoint[];
  phase_lines: PhaseLine[];
  no_go_zones: Area[];
  exfil: Area | null;
  intel: ContactEntry[];
  objective_tips: ObjectiveTip[];
  drone_time: Tick;
  /** One shared channel: calls take airtime and wait their turn. */
  radio_net: boolean;
  /** Known places without radio contact. */
  dead_zones: Area[];
}

export type ReportedStatus =
  | "moving"
  | "halted"
  | "route_complete"
  | "securing"
  | "returning"
  | "grounded"
  | "observing";

export interface PositionFix {
  tick: Tick;
  pos: Pos;
}

export interface UnitPicture {
  callsign: string;
  kind: UnitKind;
  ordered_route: Waypoint[];
  /** Part of `ordered_route` not yet reported as reached. */
  remaining_route: Waypoint[];
  last_position: PositionFix | null;
  reached: string[];
  status: ReportedStatus;
  waiting: CodewordOrder[];
  fallback: Waypoint[];
  pace: Pace;
  on_contact: ContactRule;
  compromised: boolean;
  escorting: boolean;
  launched: Tick | null;
  /** Dead-reckoned position from the last fix, route and briefed speed. */
  estimate: Estimate;
  /** Control's last call to this unit and what became of it. */
  last_order: OrderStatus | null;
}

export type OrderState = "waiting" | "sent" | "acknowledged" | "say_again" | "confirm" | "no_ack" | "withdrawn";

export interface OrderStatus {
  call: number;
  command: Command;
  queued: Tick;
  sent: Tick | null;
  state: OrderState;
}

export type Speaker = { type: "control" } | { type: "unit"; data: string } | { type: "static" };

export interface ChannelView {
  /** Who is talking, and until when. */
  on_air: [Speaker, Tick] | null;
  /** Control's own calls waiting for the channel. */
  outbox: number[];
}

export interface Estimate {
  pos: Pos;
  /** How far off the unit may be, in mm. */
  radius: number;
}

export interface BuildingReport {
  source: Source;
  persons: number | null;
  armed: boolean | null;
  reliability: Reliability;
  observed: Tick;
  received: Tick;
}

export interface BuildingEntry {
  name: string;
  pos: Pos;
  report: BuildingReport | null;
}

export interface PlayerPicture {
  briefing: Briefing;
  units: UnitPicture[];
  /** Briefing intel first, then sightings in the order first reported. */
  contacts: ContactEntry[];
  buildings: BuildingEntry[];
  objective_secured: boolean;
  channel: ChannelView;
}

export interface Recon {
  tips: number[];
  post: number | null;
  drone_points: number;
}

export interface SquadPlan {
  route: Waypoint[];
  fallback: Waypoint[];
  on_codeword: CodewordOrder[];
  pace: Pace;
  on_contact: ContactRule;
}

export interface Plan {
  recon: Recon;
  squads: SquadPlan[];
}

export interface TipOffer {
  index: number;
  id: string;
  cost: number;
}

export interface ReconMenu {
  budget: { points: number; post_cost: number; drone_s_per_point: number };
  tips: TipOffer[];
  post_callsign: string | null;
  post_sites: Waypoint[];
  post_range: number;
  drone_callsign: string | null;
  drone_range: number;
}

export type Outcome =
  | { type: "success" }
  | { type: "aborted" }
  | { type: "failed"; reason: "dawn" | "objective_moved" };

export type Criterion = "mission" | "own_people" | "civilians" | "rules" | "time";
export type Grade = "good" | "partial" | "bad";

export type Detail =
  | { type: "outcome"; outcome: Outcome }
  | { type: "compromised"; squads: number }
  | { type: "civilians"; endangered: boolean }
  | { type: "violations"; count: number }
  | { type: "time_left"; left: Tick }
  | { type: "dawn" };

export interface Grading {
  criterion: Criterion;
  grade: Grade;
  detail: Detail;
}

/** The assessment in one word (M6), worst to best. */
export type Verdict = "inquiry" | "under_review" | "satisfactory" | "commendation";

export interface Debrief {
  outcome: Outcome;
  verdict: Verdict;
  ended_at: Tick;
  time_limit: Tick;
  gradings: Grading[];
  alarm_at: Tick | null;
  enemies: { strength: number; start: Pos; pos: Pos; contacts: string[] }[];
  buildings: { name: string; pos: Pos; civilians: number; guards: number; objective: boolean }[];
  units: { callsign: string; pos: Pos; compromised: boolean }[];
  intel: { id: string; correct: boolean }[];
  /** How the night was set up. */
  variant: string | null;
  history: History;
}

export type MarkerKind =
  | "contact"
  | "compromised"
  | "alarm"
  | "codeword"
  | "garbled"
  | "lost"
  | "taking_cover"
  | "secured"
  | "not_found";

export interface Marker {
  tick: Tick;
  kind: MarkerKind;
  unit: string | null;
}

export interface History {
  /** One sample every 10 s, in points 0 to 100. */
  stress: { callsign: string; samples: number[] }[];
  markers: Marker[];
  /** Garbled reports in clear; `entry` indexes the radio log. */
  unscrambled: { entry: number; kind: ReportKind }[];
  lost_calls: number;
  garbled_calls: number;
}

/** One moment of the finished run (debrief only). */
export interface ReplayFrame {
  tick: Tick;
  picture: PlayerPicture;
  /** Radio log entries Control had by then. */
  log_len: number;
  truth: {
    units: { callsign: string; pos: Pos; compromised: boolean; stress: number; tone: Tone }[];
    enemies: { pos: Pos; strength: number; searching: boolean }[];
    alarm: boolean;
  };
}

export type Phase = "mission" | "recon" | "planning" | "briefing" | "running" | "debrief";

/** Full state, from `get_view` and the phase commands. */
export interface View {
  /** `training`, `nightlight`, ... */
  mission_id: string;
  /** Mission the debrief offers next. */
  next_mission: string | null;
  seed: number;
  phase: Phase;
  paused: boolean;
  speed: number;
  menu: ReconMenu;
  plan: Plan;
  briefing: Briefing;
  time: Tick;
  picture: PlayerPicture | null;
  radio_log: RadioEntry[];
  debrief: Debrief | null;
  tutorial: TutorialView | null;
}

/** From the `sim://update` event. */
export interface Update {
  time: Tick;
  phase: Phase;
  picture: PlayerPicture;
  entries: RadioEntry[];
  tutorial: TutorialView | null;
}

// --- M6: training, menu, save file ---

/** Parts of the screen the instructor can point at (`data-tutorial` attributes). */
export type Highlight =
  | "phase_bar"
  | "sidebar"
  | "map"
  | "top_bar"
  | "channel"
  | "units"
  | "radio"
  | "orders"
  | "replay"
  | "grades";

export type Trigger =
  | { type: "continue" }
  | { type: "phase"; phase: Phase }
  | { type: "paused" }
  | { type: "speed_changed" }
  | { type: "order"; action: ActionKind | null }
  | { type: "codeword" }
  | { type: "acknowledged" }
  | { type: "sitrep" }
  | { type: "waypoint_reached" }
  | { type: "route_complete" }
  | { type: "contact" }
  | { type: "objective_secured" };

export interface StepSpec {
  text: string;
  chapter: number;
  highlight: Highlight | null;
  until: Trigger;
}

export interface TutorialView {
  /** Step texts are `tutorial.<key>.<step.text>`. */
  key: string;
  step: StepSpec | null;
  index: number;
  total: number;
  chapters: number;
  /** Mission time stands still while the instructor talks. */
  holds: boolean;
}

export interface MissionEntry {
  id: string;
  name: string;
  text_key: string | null;
  training: boolean;
  time_limit: Tick;
  squads: number;
}

export interface Settings {
  sound: boolean;
  /** 0 to 100. */
  volume: number;
  hints: boolean;
  start_speed: number;
  fullscreen: boolean;
}

export interface MissionRecord {
  attempts: number;
  best: Verdict | null;
}

export interface Progress {
  intro_seen: boolean;
  training_done: boolean;
  missions: Record<string, MissionRecord>;
}
