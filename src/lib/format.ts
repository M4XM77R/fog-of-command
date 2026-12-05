// Display formatting only. No game rules here (architecture rule 3).
import type { Pos, Tick } from "./types";

const TICKS_PER_SECOND = 10;

/** Game time as `MM:SS`. Times before mission start get a minus sign: `-30:00`. */
export function clock(tick: number): string {
  const sign = tick < 0 ? "-" : "";
  const total = Math.floor(Math.abs(tick) / TICKS_PER_SECOND);
  const mm = String(Math.floor(total / 60)).padStart(2, "0");
  const ss = String(total % 60).padStart(2, "0");
  return `${sign}${mm}:${ss}`;
}

/** Game time as `MM:SS.t`, for the radio log. */
export function clockTenths(tick: Tick): string {
  return `${clock(tick)}.${tick % TICKS_PER_SECOND}`;
}

/** A duration, e.g. `7 s`, `4 min`. */
export function age(ticks: number): string {
  const secs = Math.floor(ticks / TICKS_PER_SECOND);
  return secs < 120 ? `${secs} s` : `${Math.floor(secs / 60)} min`;
}

const FADE_START_S = 30;
const FADE_END_S = 180;
const FADE_MIN = 0.3;

/** Display only: old contacts fade from full opacity after 30 s to 30 % at 3 min. */
export function fade(ageTicks: number): number {
  const secs = ageTicks / TICKS_PER_SECOND;
  if (secs <= FADE_START_S) return 1;
  if (secs >= FADE_END_S) return FADE_MIN;
  return 1 - ((secs - FADE_START_S) / (FADE_END_S - FADE_START_S)) * (1 - FADE_MIN);
}

/** Millimetres to metres. */
export function metres(mm: number): number {
  return mm / 1000;
}

/** A grid reference in metres, e.g. `(40.0, 12.5)`. */
export function gridRef(pos: Pos): string {
  return `(${metres(pos.x).toFixed(1)}, ${metres(pos.y).toFixed(1)})`;
}

/** A duration as `MM:SS`, never negative. */
export function duration(ticks: number): string {
  return clock(Math.max(0, ticks));
}
