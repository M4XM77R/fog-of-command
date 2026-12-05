// Radio sounds, made on the fly with the Web Audio API (DESIGN.md: radio static and
// acknowledgement tones, no music). No audio files. Display only, no game rules.
import type { RadioEntry } from "./types";

const STORAGE_KEY = "fog.muted";

let ctx: AudioContext | null = null;
let noise: AudioBuffer | null = null;
let muted = localStorage.getItem(STORAGE_KEY) === "1";

/** Browsers only allow sound after a user gesture: call this from one. */
export function wake(): void {
  if (!ctx) {
    try {
      ctx = new AudioContext();
    } catch {
      return;
    }
    const length = ctx.sampleRate;
    noise = ctx.createBuffer(1, length, ctx.sampleRate);
    const data = noise.getChannelData(0);
    for (let i = 0; i < length; i++) data[i] = Math.random() * 2 - 1;
  }
  if (ctx.state === "suspended") void ctx.resume();
}

export function isMuted(): boolean {
  return muted;
}

export function setMuted(value: boolean): void {
  muted = value;
  localStorage.setItem(STORAGE_KEY, value ? "1" : "0");
}

/** Band-passed noise: the hiss of an open channel. `crackle` makes it break up. */
function hiss(seconds: number, volume: number, crackle = false): void {
  if (!ctx || !noise || muted) return;
  const src = ctx.createBufferSource();
  src.buffer = noise;
  const band = ctx.createBiquadFilter();
  band.type = "bandpass";
  band.frequency.value = 1800;
  band.Q.value = 0.8;
  const gain = ctx.createGain();
  const now = ctx.currentTime;
  gain.gain.setValueAtTime(0, now);
  gain.gain.linearRampToValueAtTime(volume, now + 0.01);
  if (crackle) {
    for (let t = 0.03; t < seconds; t += 0.04) {
      gain.gain.setValueAtTime(Math.random() < 0.5 ? volume * 1.6 : volume * 0.1, now + t);
    }
  }
  gain.gain.setValueAtTime(volume, now + seconds - 0.02);
  gain.gain.linearRampToValueAtTime(0, now + seconds);
  src.connect(band).connect(gain).connect(ctx.destination);
  src.start(now, Math.random() * 0.5, seconds);
}

/** A short tone, e.g. the acknowledgement beep. */
function beep(freq: number, at: number, seconds: number, volume: number): void {
  if (!ctx || muted) return;
  const osc = ctx.createOscillator();
  osc.type = "sine";
  osc.frequency.value = freq;
  const gain = ctx.createGain();
  const start = ctx.currentTime + at;
  gain.gain.setValueAtTime(0, start);
  gain.gain.linearRampToValueAtTime(volume, start + 0.01);
  gain.gain.linearRampToValueAtTime(0, start + seconds);
  osc.connect(gain).connect(ctx.destination);
  osc.start(start);
  osc.stop(start + seconds + 0.02);
}

/** Plays what a new radio log entry sounds like. Many at once: only the first. */
export function play(entries: RadioEntry[]): void {
  const e = entries[0];
  if (!e || muted) return;
  if (e.type === "order") {
    // Control keys the radio: a click and a short hiss.
    hiss(0.12, 0.05);
    return;
  }
  if (e.type !== "report") return;
  if (e.gaps.length > 0) {
    hiss(0.7, 0.12, true);
    return;
  }
  switch (e.kind.type) {
    case "acknowledged":
    case "codeword_received":
      hiss(0.15, 0.06);
      beep(1200, 0.17, 0.07, 0.08);
      beep(1600, 0.26, 0.07, 0.08);
      break;
    case "contact":
    case "compromised":
    case "taking_cover":
      hiss(0.35, 0.09);
      beep(900, 0.37, 0.12, 0.08);
      break;
    default:
      hiss(0.25, 0.06);
  }
}
