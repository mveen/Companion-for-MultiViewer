// The list of radar images from LibreWXR (a RainViewer-compatible API).
// Pure functions, covered by frames.test.ts.

/** Fixed on purpose: the answer is never allowed to send us to another server. */
export const RADAR_HOST = "https://api.librewxr.net";
export const MANIFEST_URL = `${RADAR_HOST}/public/weather-maps.json`;

/** `real`: a RainViewer radar image, used for the past where LibreWXR only estimates. */
export type Frame = { time: number; path: string; forecast: boolean; real?: true };

export const PATH = /^\/v2\/[A-Za-z0-9_\-/]+$/;

export function readList(raw: unknown, forecast: boolean): Frame[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((item) => {
    const f = item as { time?: unknown; path?: unknown } | null;
    if (!f || typeof f.time !== "number" || !Number.isFinite(f.time)) return [];
    if (typeof f.path !== "string" || !PATH.test(f.path)) return [];
    return [{ time: f.time, path: f.path, forecast }];
  });
}

/** What is shown: from this long before the newest observation until this long after it. */
export const BACK_SECONDS = 10 * 60;
export const AHEAD_SECONDS = 60 * 60;

/** Observed frames followed by forecast frames, oldest first. Empty when unusable. */
export function parseManifest(raw: unknown): Frame[] {
  const radar = (raw as { radar?: { past?: unknown; nowcast?: unknown } } | null)?.radar;
  const past = readList(radar?.past, false).sort((a, b) => a.time - b.time);
  if (past.length === 0) return [];
  const latest = past[past.length - 1].time;
  const ahead = readList(radar?.nowcast, true)
    .filter((f) => f.time > latest && f.time <= latest + AHEAD_SECONDS)
    .sort((a, b) => a.time - b.time);
  return [...past.filter((f) => f.time >= latest - BACK_SECONDS), ...ahead];
}

/** Index of the newest observed frame, or -1. */
export function latestObserved(frames: readonly Frame[]): number {
  let found = -1;
  frames.forEach((f, i) => {
    if (!f.forecast) found = i;
  });
  return found;
}

/** Radar images arrive every 10 minutes, about 10 minutes late. */
export const STALE_MINUTES = 30;

export function ageMinutes(time: number, nowMs: number): number {
  return Math.max(0, Math.round((nowMs / 1000 - time) / 60));
}

/** Minutes between a frame and the newest observed frame (negative: earlier). */
export function offsetMinutes(frame: Frame, frames: readonly Frame[]): number {
  const base = frames[latestObserved(frames)];
  return base ? Math.round((frame.time - base.time) / 60) : 0;
}

/** RainViewer's free service gives no finer images than this. */
export const REAL_ZOOM_MAX = 7;
export const REAL_HOST = "https://tilecache.rainviewer.com";

export function imageZoom(frame: Frame, zoom: number): number {
  return frame.real ? Math.min(zoom, REAL_ZOOM_MAX) : zoom;
}

export function imageUrl(frame: Frame, zoom: number, lat: number, lon: number): string {
  // LibreWXR: colour scheme 0 = raw values (we colour them ourselves). RainViewer
  // only has its own scheme 2, which we translate back. 0_0 = no smoothing, no snow.
  const [host, scheme] = frame.real ? [REAL_HOST, 2] : [RADAR_HOST, 0];
  const at = `${imageZoom(frame, zoom)}/${lat.toFixed(4)}/${lon.toFixed(4)}`;
  return `${host}${frame.path}/512/${at}/${scheme}/0_0.png`;
}

/** One change per second; the newest observation and the end last twice as long. */
export const STEP_MS = 1000;
const PAUSE_MS = 2000;

/** How long each frame stays on screen. The newest observation and the end linger. */
export function holdMs(index: number, frames: readonly Frame[]): number {
  if (index === latestObserved(frames) || index === frames.length - 1) return PAUSE_MS;
  return STEP_MS;
}

/** Axis label for a time step: "-10 min", "now", "+25 min", "+1:00". `now`: that word in the language of the app. */
export function formatOffset(minutes: number, now: string): string {
  const m = Math.round(minutes);
  if (m === 0) return now;
  if (m < 0) return `\u2212${-m} min`;
  if (m < 60) return `+${m} min`;
  return `+${Math.floor(m / 60)}:${String(m % 60).padStart(2, "0")}`;
}
