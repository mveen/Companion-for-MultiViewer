// RainViewer: real radar for the past, at circuits where LibreWXR only has an
// estimate there. Free for personal use, 10-minute steps, no forecast.
// Pure functions, covered by rainviewer.test.ts.

import { latestObserved, readList, type Frame } from "./frames";
import { recolourBy } from "./palette";

export const REAL_MANIFEST_URL = "https://api.rainviewer.com/public/weather-maps.json";
export const REAL_BACK_SECONDS = 20 * 60;
/** Further behind the estimate than this, it is not worth mixing in. */
const LAG_SECONDS = 10 * 60;

export function parseRainViewer(raw: unknown): Frame[] {
  const radar = (raw as { radar?: { past?: unknown } } | null)?.radar;
  const past = readList(radar?.past, false).sort((a, b) => a.time - b.time);
  if (past.length === 0) return [];
  const latest = past[past.length - 1].time;
  return past.filter((f) => f.time >= latest - REAL_BACK_SECONDS).map((f) => ({ ...f, real: true as const }));
}

/** Radar for the past, the estimate's forecast after it. */
export function mergeFrames(estimate: Frame[], real: Frame[]): Frame[] {
  const theirs = estimate[latestObserved(estimate)];
  const newest = real[real.length - 1];
  if (!theirs || !newest || newest.time < theirs.time - LAG_SECONDS) return estimate;
  return [...real, ...estimate.filter((f) => f.forecast && f.time > newest.time)];
}

// RainViewer's published "Universal Blue" table (rainviewer.com/api/color-schemes),
// opaque colours for 15 to 65 dBZ, then the one for 75 dBZ and above.
const SOLID = `
  88ddee 6cd1eb 51c5e8 36bae5 1baee2 00a3e0 009ad5 0091ca
  0088bf 007fb4 0077aa 0070a3 00699c 006295 005b8e 005588
  005180 004e78 004a70 004768 ffee00 ffe000 ffd200 ffc500
  ffb700 ffaa00 ff9f00 ff9500 ff8b00 ff8100 ff4400 f23600
  e62800 d91b00 cd0d00 c10000 a80000 8f0000 760000 5d0000
  ffaaff ff9fff ff95ff ff8bff ff81ff ff77ff ff6cff ff62ff
  ff58ff ff4eff ffffff 00ff00
`
  .trim()
  .split(/\s+/)
  .map((hex, i, all) => ({
    dbz: i === all.length - 1 ? 75 : 15 + i,
    rgb: [0, 2, 4].map((at) => parseInt(hex.slice(at, at + 2), 16)),
  }));

/** Below 15 dBZ the colours are see-through; from this opacity on it is 10 dBZ or more. */
const FAINT_RAIN_ALPHA = 145;

export function dbzFromColour(r: number, g: number, b: number, a: number): number | null {
  if (a < FAINT_RAIN_ALPHA) return null;
  // See-through pixels lose colour precision on a canvas, their opacity does not.
  if (a < 250) return 10;
  let best = SOLID[0];
  let off = Infinity;
  for (const entry of SOLID) {
    const [er, eg, eb] = entry.rgb;
    const distance = (r - er) ** 2 + (g - eg) ** 2 + (b - eb) ** 2;
    if (distance < off) [best, off] = [entry, distance];
  }
  return best.dbz;
}

/** Gives RainViewer's pixels our own colours. Returns how many show rain. */
export function recolourRainViewer(pixels: Uint8ClampedArray): number {
  return recolourBy(pixels, (i) => dbzFromColour(pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]));
}
