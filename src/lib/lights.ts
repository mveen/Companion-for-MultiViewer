// The lights (Philips Hue): which situation gives which colour, and what the lights go
// back to. Pure functions; the lights themselves are driven by src-tauri/src/lights.rs,
// which reads these settings under the same names.
import type { MessageKey } from "./i18n/core";

/** Situations that last until the track status changes, then those that are over at once. */
export const LASTING = ["yellow", "safetyCar", "virtualSafetyCar", "virtualSafetyCarEnding", "red"] as const;
export const MOMENTS = ["green", "chequered", "crash"] as const;
export const SITUATIONS = [...LASTING, ...MOMENTS] as const;
export type Situation = (typeof SITUATIONS)[number];

export const isMoment = (s: Situation): boolean => (MOMENTS as readonly string[]).includes(s);

export type LightRule = {
  on: boolean;
  /** "#rrggbb" */
  colour: string;
  /** Per cent. */
  brightness: number;
  /** As long as the situation lasts; otherwise `seconds`. A moment always has a length. */
  hold: boolean;
  seconds: number;
};

/** What the lights go back to. */
export type LightBase = { kind: "scene"; id: string; smart: boolean } | { kind: "colour"; colour: string; brightness: number } | { kind: "off" };

export type LightsSettings = {
  enabled: boolean;
  /** The chosen room or zone (its `grouped_light` in the Hue Bridge); "" = none yet. */
  group: string;
  /** null = not chosen yet. */
  base: LightBase | null;
  rules: Record<Situation, LightRule>;
};

export const BRIGHTNESS_MIN = 1;
export const BRIGHTNESS_MAX = 100;
export const BRIGHTNESS_STEP = 5;
export const SECONDS_MIN = 1;
export const SECONDS_MAX = 600;

export const DEFAULT_LIGHTS: LightsSettings = {
  enabled: false,
  group: "",
  base: null,
  rules: {
    yellow: { on: true, colour: "#ffd000", brightness: 70, hold: true, seconds: 10 },
    safetyCar: { on: true, colour: "#ff8000", brightness: 80, hold: true, seconds: 15 },
    virtualSafetyCar: { on: true, colour: "#ff8000", brightness: 60, hold: true, seconds: 15 },
    virtualSafetyCarEnding: { on: true, colour: "#b0ff00", brightness: 60, hold: true, seconds: 10 },
    red: { on: true, colour: "#ff0000", brightness: 100, hold: true, seconds: 30 },
    green: { on: true, colour: "#00ff00", brightness: 80, hold: false, seconds: 5 },
    chequered: { on: true, colour: "#ffffff", brightness: 100, hold: false, seconds: 10 },
    crash: { on: false, colour: "#8000ff", brightness: 100, hold: false, seconds: 8 },
  },
};

/** "#rrggbb" in small letters, also from "FF0000"; null when it is no colour. */
export function readColour(value: unknown): string | null {
  const m = typeof value === "string" ? /^#?([0-9a-f]{6})$/i.exec(value.trim()) : null;
  return m ? `#${m[1].toLowerCase()}` : null;
}

function whole(value: unknown, min: number, max: number, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? Math.min(max, Math.max(min, Math.round(value))) : fallback;
}

/** Names of the Hue Bridge: letters, digits and dashes. */
const isId = (value: unknown): value is string => typeof value === "string" && /^[\w-]{1,64}$/.test(value);
const record = (raw: unknown): Record<string, unknown> => (typeof raw === "object" && raw !== null ? (raw as Record<string, unknown>) : {});

function readBase(raw: unknown): LightBase | null {
  const b = record(raw);
  if (b.kind === "off") return { kind: "off" };
  if (b.kind === "scene" && isId(b.id)) return { kind: "scene", id: b.id, smart: b.smart === true };
  const colour = readColour(b.colour);
  if (b.kind === "colour" && colour) return { kind: "colour", colour, brightness: whole(b.brightness, BRIGHTNESS_MIN, BRIGHTNESS_MAX, 60) };
  return null;
}

/** Turns anything into valid settings. Bad fields fall back to the default. */
export function normalizeLights(raw: unknown): LightsSettings {
  const input = record(raw);
  const given = record(input.rules);
  const group = isId(input.group) ? input.group : "";
  const base = group ? readBase(input.base) : null;
  const rules = Object.fromEntries(
    SITUATIONS.map((s) => {
      const r = record(given[s]);
      const usual = DEFAULT_LIGHTS.rules[s];
      const rule: LightRule = {
        on: typeof r.on === "boolean" ? r.on : usual.on,
        colour: readColour(r.colour) ?? usual.colour,
        brightness: whole(r.brightness, BRIGHTNESS_MIN, BRIGHTNESS_MAX, usual.brightness),
        hold: !isMoment(s) && (typeof r.hold === "boolean" ? r.hold : usual.hold),
        seconds: whole(r.seconds, SECONDS_MIN, SECONDS_MAX, usual.seconds),
      };
      return [s, rule];
    }),
  ) as Record<Situation, LightRule>;
  // Without a way back the lights are never touched, so "on" would say something untrue.
  return { enabled: input.enabled === true && base !== null, group, base, rules };
}

// ---- What the core tells (src-tauri/src/lights_task.rs and hue.rs) ----

export type HueError = "unreachable" | "certificate" | "linkButton" | "refused" | "gone" | "address" | "notHue" | "notPaired" | "other";

export type LightsStatus = {
  bridge: { name: string; model: string; address: string } | null;
  error: HueError | null;
  /** What Companion shows now; null = the lights are yours. */
  showing: Situation | "base" | null;
};

export type FoundBridge = { id: string; address: string };
export type HueScene = { id: string; name: string; smart: boolean };
export type HueRoom = { id: string; name: string; zone: boolean; scenes: HueScene[] };

const ERRORS: readonly HueError[] = ["unreachable", "certificate", "linkButton", "refused", "gone", "address", "notHue", "notPaired", "other"];

export function errorKey(error: unknown): MessageKey {
  return `lights.error.${ERRORS.find((e) => e === error) ?? "other"}`;
}

const NAMES: Record<Situation, MessageKey> = {
  yellow: "track.yellow",
  safetyCar: "track.safetyCar",
  virtualSafetyCar: "track.virtualSafetyCar",
  virtualSafetyCarEnding: "track.virtualSafetyCarEnding",
  red: "track.red",
  green: "lights.green",
  chequered: "lights.chequered",
  crash: "lights.crash",
};
export const situationKey = (s: Situation): MessageKey => NAMES[s];

/** One line about how the lights are doing, for the settings window. */
export function lightsLine(status: LightsStatus | null, lights: LightsSettings): { tone: "ok" | "warn" | "off"; key: MessageKey; situation?: Situation } {
  if (!status?.bridge) return { tone: "off", key: "lights.line.notPaired" };
  if (status.error) return { tone: "warn", key: errorKey(status.error) };
  if (!lights.base) return { tone: "off", key: "lights.line.incomplete" };
  if (status.showing && status.showing !== "base") return { tone: "ok", key: "lights.line.showing", situation: status.showing };
  return lights.enabled ? { tone: "ok", key: "lights.line.ready" } : { tone: "off", key: "lights.line.off" };
}

/** The same in a word or two, for the row in the settings window. */
export function lightsShort({ tone, key, situation }: ReturnType<typeof lightsLine>): MessageKey {
  if (situation) return situationKey(situation);
  if (tone === "warn") return "lights.short.problem";
  if (tone === "ok") return "lights.short.on";
  return key === "lights.line.off" ? "lights.short.off" : "lights.short.setUp";
}

/** The choice in the list of ways back, as one text, and back again. */
export function baseValue(base: LightBase | null): string {
  if (!base) return "";
  return base.kind === "scene" ? `${base.smart ? "smart" : "scene"}:${base.id}` : base.kind;
}

export function readBaseValue(value: string): LightBase | null {
  if (value === "off") return { kind: "off" };
  if (value === "colour") return { kind: "colour", colour: "#ffd9a0", brightness: 60 };
  const m = /^(scene|smart):(.+)$/.exec(value);
  return m ? { kind: "scene", id: m[2], smart: m[1] === "smart" } : null;
}
