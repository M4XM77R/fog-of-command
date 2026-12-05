// Display formatting only. No game rules here (architecture rule 3).
import type { Pos, Tick } from "./types";

const TICKS_PER_SECOND = 10;

/** Game time as `MM:SS`. */
export function clock(tick: Tick): string {
  const total = Math.floor(tick / TICKS_PER_SECOND);
  const mm = String(Math.floor(total / 60)).padStart(2, "0");
  const ss = String(total % 60).padStart(2, "0");
  return `${mm}:${ss}`;
}

/** Game time as `MM:SS.t`, for the radio log. */
export function clockTenths(tick: Tick): string {
  return `${clock(tick)}.${tick % TICKS_PER_SECOND}`;
}

/** A duration in whole seconds, e.g. `7 s`. */
export function age(ticks: Tick): string {
  return `${Math.floor(ticks / TICKS_PER_SECOND)} s`;
}

/** Millimetres to metres. */
export function metres(mm: number): number {
  return mm / 1000;
}

/** A grid reference in metres, e.g. `(40.0, 12.5)`. */
export function gridRef(pos: Pos): string {
  return `(${metres(pos.x).toFixed(1)}, ${metres(pos.y).toFixed(1)})`;
}
