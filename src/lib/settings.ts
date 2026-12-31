// Settings the user can change in the configuration window.
// Pure functions (no Svelte, no browser) so they are covered by settings.test.ts.

import { DEFAULT_TRIGGERS, normalizeTriggers, type Triggers } from "./director";
import { DEFAULT_LIGHTS, normalizeLights, type LightsSettings } from "./lights";
import { DRIVER_VIEWS, type DriverView } from "./driverLine";
import type { BattleRules } from "./race";
import { circuitByKey, type CircuitChoice } from "./radar/circuits";
import { RANGES_KM, type RangeKm } from "./radar/geo";
import { LEAD_IN_DEFAULT, LEAD_IN_MAX, LEAD_IN_MIN, normalizeShortcuts, DEFAULT_SHORTCUTS, type ShortcutKeys } from "./shortcuts";
import { MAP_DRIVERS, SECTOR_VIEWS, type MapDrivers, type SectorView } from "./sectors";
import { normalizeFollows, normalizeTextSize, TEXT_SIZE_DEFAULT } from "./textSize";
import { DRIVER_SLOTS, TEXT_FOLLOWS } from "./windows";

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
  /** Keep all MultiViewer screens in step with the lead screen, every minute. */
  syncEnabled: boolean;
  /** Title of the screen the others follow. */
  syncLead: string;
  /** Jumping to a moment starts this many seconds before it. */
  jumpSeconds: number;
  /** Racing number per "my driver" window; empty = not chosen. */
  drivers: string[];
  /** The look of each "my driver" window: everything about him, or one line over the video. */
  driverViews: DriverView[];
  battle: BattleRules;
  /** Knockout board: rows shown above and below the cut-off line. */
  qualiRows: number;
  /** Knockout board: a bar with mini sectors for each car on a flying lap, also for those higher up. */
  qualiLapBars: boolean;
  /** Time lost by a pit stop, in seconds, until the race has measured its own. */
  pitLoss: number;
  /** Racing number for "if he pits now"; empty = the first "my driver". */
  pitDriver: string;
  /** Under the Safety Car a stop costs this share of the normal pit loss, in per cent. */
  scLossShare: number;
  /** The same under the Virtual Safety Car. */
  vscLossShare: number;
  /**
   * Pit loss the user typed in, per F1 circuit key (as the broadcast shows it before
   * the race). Goes above everything Companion measures or knows.
   */
  pitLossOwn: Record<string, OwnPitLoss>;
  /** Fixed text size in px, for windows whose text does not follow the window size. */
  textSize: number;
  /** Per kind of window (see textSize.ts): true = the text grows and shrinks with the window. */
  textFollowsWindow: Record<string, boolean>;
  /** Look of the configuration window: follow macOS, or always dark or light. The overlays keep their F1 TV look. */
  appearance: Appearance;
  /** Open the matching window profile by itself when MultiViewer shows a new practice, qualifying or race session. */
  autoProfile: boolean;
  /** Start MultiViewer together with Companion, if it is not running yet. */
  startMultiViewer: boolean;
  /** After Companion started MultiViewer: open the session that is live on F1 TV. */
  openLiveSession: boolean;
  /** Look for a newer version of Companion when it starts. Installing always waits for the user. */
  checkUpdates: boolean;
  /** Director: which kinds of moments it switches the onboard for. */
  directorTriggers: Triggers;
  /** Global keyboard shortcuts per action ("Control+Alt+KeyR"); "" = off. */
  shortcuts: ShortcutKeys;
  /** Skipping a red flag or jumping to the session start lands this many seconds before it. */
  skipLeadIn: number;
  /** Tyre wear: show the column about the two-compound rule. */
  tyresShowRule: boolean;
  /** Sector overview: blocks in a row, or the shape of the circuit. */
  sectorsView: SectorView;
  /** Which cars the circuit shows. */
  sectorsDrivers: MapDrivers;
  /** How far the circuit is turned clockwise, in degrees, per F1 circuit key. Not there = north at the top. */
  sectorsTurn: Record<string, number>;
  /** Philips Hue: which room, what it goes back to, and the light per situation. */
  lights: LightsSettings;
};

export type OwnPitLoss = { normal: number | null; vsc: number | null };
export const OWN_LOSS_MIN = 3;
export const OWN_LOSS_MAX = 60;

function ownLoss(value: unknown): number | null {
  if (typeof value !== "number" || !Number.isFinite(value) || value < OWN_LOSS_MIN || value > OWN_LOSS_MAX) return null;
  return Math.round(value * 10) / 10;
}

function ownLosses(raw: unknown): Record<string, OwnPitLoss> {
  const out: Record<string, OwnPitLoss> = {};
  if (typeof raw !== "object" || raw === null) return out;
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    if (!/^\d{1,4}$/.test(key) || typeof value !== "object" || value === null) continue;
    const v = value as Record<string, unknown>;
    const entry = { normal: ownLoss(v.normal), vsc: ownLoss(v.vsc) };
    if (entry.normal !== null || entry.vsc !== null) out[key] = entry;
  }
  return out;
}

export const TURN_MAX = 180;
export const TURN_STEP = 5;

function turns(raw: unknown): Record<string, number> {
  const out: Record<string, number> = {};
  if (typeof raw !== "object" || raw === null) return out;
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    if (!/^\d{1,4}$/.test(key)) continue;
    const degrees = clampInt(value, -TURN_MAX, TURN_MAX, 0);
    if (degrees !== 0) out[key] = degrees;
  }
  return out;
}

export const APPEARANCES = ["auto", "dark", "light"] as const;
export type Appearance = (typeof APPEARANCES)[number];

export const JUMP_SECONDS_MIN = 0;
export const JUMP_SECONDS_MAX = 120;

/** Limits and step per battle rule. */
export const BATTLE_LIMITS: Record<keyof BattleRules, { min: number; max: number; step: number }> = {
  nowGap: { min: 0.3, max: 2, step: 0.1 },
  dropGap: { min: 0.3, max: 3, step: 0.1 },
  comingGap: { min: 0.5, max: 8, step: 0.5 },
  minClosing: { min: 0.1, max: 2, step: 0.1 },
  maxLaps: { min: 1, max: 20, step: 1 },
  skipStart: { min: 0, max: 10, step: 1 },
  skipAfter: { min: 0, max: 5, step: 1 },
  maxRows: { min: 1, max: 10, step: 1 },
};

export const QUALI_ROWS_MIN = 1;
export const QUALI_ROWS_MAX = 11;
export const PIT_LOSS_MIN = 10;
export const PIT_LOSS_MAX = 40;
export const PIT_LOSS_STEP = 0.5;
/** Limits of `scLossShare` and `vscLossShare`, in per cent. */
export const LOSS_SHARE_MIN = 30;
export const LOSS_SHARE_MAX = 90;
export const LOSS_SHARE_STEP = 5;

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
  syncEnabled: true,
  syncLead: "F1 LIVE",
  jumpSeconds: 15,
  drivers: ["", "", "", ""],
  driverViews: ["panel", "panel", "panel", "panel"],
  battle: {
    nowGap: 1.0,
    dropGap: 1.5,
    comingGap: 3.0,
    minClosing: 0.3,
    maxLaps: 5,
    skipStart: 2,
    skipAfter: 2,
    maxRows: 5,
  },
  qualiRows: 4,
  qualiLapBars: false,
  pitLoss: 21,
  pitDriver: "",
  scLossShare: 55,
  vscLossShare: 70,
  pitLossOwn: {},
  textSize: TEXT_SIZE_DEFAULT,
  textFollowsWindow: { ...TEXT_FOLLOWS },
  appearance: "auto",
  autoProfile: true,
  startMultiViewer: true,
  openLiveSession: true,
  checkUpdates: true,
  directorTriggers: { ...DEFAULT_TRIGGERS },
  shortcuts: { ...DEFAULT_SHORTCUTS },
  tyresShowRule: true,
  sectorsView: "blocks",
  sectorsDrivers: "mine",
  sectorsTurn: {},
  skipLeadIn: LEAD_IN_DEFAULT,
  lights: DEFAULT_LIGHTS,
};

function lossShare(value: unknown, fallback: number): number {
  const n = clampInt(value, LOSS_SHARE_MIN, LOSS_SHARE_MAX, fallback);
  return Math.round(n / LOSS_SHARE_STEP) * LOSS_SHARE_STEP;
}

function clampInt(value: unknown, min: number, max: number, fallback: number): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, Math.round(value)));
}

function battleRules(raw: unknown): BattleRules {
  const input = typeof raw === "object" && raw !== null ? (raw as Record<string, unknown>) : {};
  const out = { ...DEFAULT_SETTINGS.battle };
  for (const key of Object.keys(out) as (keyof BattleRules)[]) {
    const value = input[key];
    if (typeof value !== "number" || !Number.isFinite(value)) continue;
    const { min, max, step } = BATTLE_LIMITS[key];
    const decimals = step < 1 ? 1 : 0;
    out[key] = Number(Math.min(max, Math.max(min, value)).toFixed(decimals));
  }
  // A running battle cannot disappear before it could have started.
  out.dropGap = Math.max(out.dropGap, out.nowGap);
  return out;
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
    syncEnabled: typeof input.syncEnabled === "boolean" ? input.syncEnabled : DEFAULT_SETTINGS.syncEnabled,
    syncLead:
      typeof input.syncLead === "string" && input.syncLead.trim()
        ? input.syncLead.trim().slice(0, 60)
        : DEFAULT_SETTINGS.syncLead,
    jumpSeconds: clampInt(input.jumpSeconds, JUMP_SECONDS_MIN, JUMP_SECONDS_MAX, DEFAULT_SETTINGS.jumpSeconds),
    drivers: Array.from({ length: DRIVER_SLOTS }, (_, i) => {
      const number = Array.isArray(input.drivers) ? input.drivers[i] : "";
      return typeof number === "string" && /^\d{1,3}$/.test(number) ? number : "";
    }),
    driverViews: Array.from({ length: DRIVER_SLOTS }, (_, i) => {
      const view: unknown = Array.isArray(input.driverViews) ? input.driverViews[i] : undefined;
      return DRIVER_VIEWS.find((v) => v === view) ?? "panel";
    }),
    battle: battleRules(input.battle),
    qualiRows: clampInt(input.qualiRows, QUALI_ROWS_MIN, QUALI_ROWS_MAX, DEFAULT_SETTINGS.qualiRows),
    qualiLapBars: typeof input.qualiLapBars === "boolean" ? input.qualiLapBars : DEFAULT_SETTINGS.qualiLapBars,
    pitLoss:
      typeof input.pitLoss === "number" && Number.isFinite(input.pitLoss)
        ? Math.round(Math.min(PIT_LOSS_MAX, Math.max(PIT_LOSS_MIN, input.pitLoss)) / PIT_LOSS_STEP) * PIT_LOSS_STEP
        : DEFAULT_SETTINGS.pitLoss,
    pitDriver: typeof input.pitDriver === "string" && /^\d{1,3}$/.test(input.pitDriver) ? input.pitDriver : "",
    scLossShare: lossShare(input.scLossShare, DEFAULT_SETTINGS.scLossShare),
    vscLossShare: lossShare(input.vscLossShare, DEFAULT_SETTINGS.vscLossShare),
    pitLossOwn: ownLosses(input.pitLossOwn),
    textSize: normalizeTextSize(input.textSize),
    textFollowsWindow: normalizeFollows(input.textFollowsWindow),
    appearance: APPEARANCES.find((a) => a === input.appearance) ?? DEFAULT_SETTINGS.appearance,
    autoProfile: typeof input.autoProfile === "boolean" ? input.autoProfile : DEFAULT_SETTINGS.autoProfile,
    startMultiViewer: typeof input.startMultiViewer === "boolean" ? input.startMultiViewer : DEFAULT_SETTINGS.startMultiViewer,
    openLiveSession: typeof input.openLiveSession === "boolean" ? input.openLiveSession : DEFAULT_SETTINGS.openLiveSession,
    checkUpdates: typeof input.checkUpdates === "boolean" ? input.checkUpdates : DEFAULT_SETTINGS.checkUpdates,
    directorTriggers: normalizeTriggers(input.directorTriggers),
    shortcuts: normalizeShortcuts(input.shortcuts),
    skipLeadIn: clampInt(input.skipLeadIn, LEAD_IN_MIN, LEAD_IN_MAX, DEFAULT_SETTINGS.skipLeadIn),
    tyresShowRule: typeof input.tyresShowRule === "boolean" ? input.tyresShowRule : DEFAULT_SETTINGS.tyresShowRule,
    sectorsView: SECTOR_VIEWS.find((v) => v === input.sectorsView) ?? DEFAULT_SETTINGS.sectorsView,
    sectorsDrivers: MAP_DRIVERS.find((d) => d === input.sectorsDrivers) ?? DEFAULT_SETTINGS.sectorsDrivers,
    sectorsTurn: turns(input.sectorsTurn),
    lights: normalizeLights(input.lights),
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
