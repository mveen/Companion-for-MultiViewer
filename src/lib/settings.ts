// Settings the user can change in the configuration window.
// Pure functions (no Svelte, no browser) so they are covered by settings.test.ts.

export type Settings = {
  /** How long a race control message stays on screen, in seconds. */
  raceControlDisplaySeconds: number;
  /** Show "Lap n" in front of the race control message. */
  raceControlShowLap: boolean;
  /** Minimum number of rows in the sector overview (grows if a higher sector is reported). */
  sectorCount: number;
};

export const DISPLAY_SECONDS_MIN = 1;
export const DISPLAY_SECONDS_MAX = 30;
export const SECTOR_COUNT_MIN = 1;
export const SECTOR_COUNT_MAX = 40;

export const DEFAULT_SETTINGS: Settings = {
  raceControlDisplaySeconds: 4,
  raceControlShowLap: false,
  sectorCount: 19,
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
    sectorCount: clampInt(
      input.sectorCount,
      SECTOR_COUNT_MIN,
      SECTOR_COUNT_MAX,
      DEFAULT_SETTINGS.sectorCount,
    ),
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
