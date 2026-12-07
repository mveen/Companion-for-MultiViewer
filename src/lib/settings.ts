// Settings the user can change in the configuration window.
// Pure functions (no Svelte, no browser) so they are covered by settings.test.ts.

import { circuitByKey, type CircuitChoice } from "./radar/circuits";
import { RANGES_KM, type RangeKm } from "./radar/geo";

export type Settings = {
  /** How long a race control message stays on screen, in seconds. */
  raceControlDisplaySeconds: number;
  /** Show "Lap n" in front of the race control message. */
  raceControlShowLap: boolean;
  /** How long a crash alert stays on screen while the car is still stopped, in seconds. */
  crashDisplaySeconds: number;
  /** Which circuit the rain radar shows: the session's, or one picked by hand. */
  radarCircuit: CircuitChoice;
  /** Distance from the circuit to the edge of the radar window. */
  radarRangeKm: RangeKm;
};

export const DISPLAY_SECONDS_MIN = 1;
export const DISPLAY_SECONDS_MAX = 30;

export const CRASH_SECONDS_MIN = 5;
export const CRASH_SECONDS_MAX = 120;

export const DEFAULT_SETTINGS: Settings = {
  raceControlDisplaySeconds: 4,
  raceControlShowLap: false,
  crashDisplaySeconds: 30,
  radarCircuit: "auto",
  radarRangeKm: 50,
};

function clampInt(value: unknown, min: number, max: number, fallback: number): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, Math.round(value)));
}

/** Turns anything (including garbage) into valid settings. Bad fields fall back to the default. */
export function normalizeSettings(raw: unknown): Settings {
  const input = typeof raw === "object" && raw !== null ? (raw as Record<string, unknown>) : {};
  return {
    raceControlDisplaySeconds: clampInt(
      input.raceControlDisplaySeconds,
      DISPLAY_SECONDS_MIN,
      DISPLAY_SECONDS_MAX,
      DEFAULT_SETTINGS.raceControlDisplaySeconds,
    ),
    raceControlShowLap:
      typeof input.raceControlShowLap === "boolean"
        ? input.raceControlShowLap
        : DEFAULT_SETTINGS.raceControlShowLap,
    crashDisplaySeconds: clampInt(
      input.crashDisplaySeconds,
      CRASH_SECONDS_MIN,
      CRASH_SECONDS_MAX,
      DEFAULT_SETTINGS.crashDisplaySeconds,
    ),
    radarCircuit:
      typeof input.radarCircuit === "number" && circuitByKey(input.radarCircuit)
        ? input.radarCircuit
        : DEFAULT_SETTINGS.radarCircuit,
    radarRangeKm: RANGES_KM.find((r) => r === input.radarRangeKm) ?? DEFAULT_SETTINGS.radarRangeKm,
  };
}

/** Reads the text that was saved earlier. Never throws. */
export function parseSettings(text: string | null | undefined): Settings {
  if (!text) return { ...DEFAULT_SETTINGS };
  try {
    return normalizeSettings(JSON.parse(text));
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}
