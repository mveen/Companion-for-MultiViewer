// Our own colours for the raw radar values. Raw pixel: red = dBZ + 32 (bit 7
// marks snow), transparent = no echo. Pure functions, covered by palette.test.ts.

export type Level = { from: number; rgba: [number, number, number, number] };

/** From light drizzle to hail, by reflectivity in dBZ. */
export const LEVELS: readonly Level[] = [
  { from: 10, rgba: [125, 211, 252, 180] },
  { from: 20, rgba: [37, 131, 235, 195] },
  { from: 30, rgba: [250, 204, 21, 215] },
  { from: 38, rgba: [249, 115, 22, 225] },
  { from: 45, rgba: [220, 38, 38, 235] },
  { from: 52, rgba: [217, 70, 239, 240] },
];

export function levelFor(dbz: number): Level | null {
  let found: Level | null = null;
  for (const level of LEVELS) if (dbz >= level.from) found = level;
  return found;
}

/**
 * Recolours RGBA pixels in place. Returns how many pixels show rain, so the window
 * can say "no rain" instead of just showing an empty map.
 */
export function recolourBy(pixels: Uint8ClampedArray, dbzAt: (index: number) => number | null): number {
  let wet = 0;
  for (let i = 0; i < pixels.length; i += 4) {
    const dbz = dbzAt(i);
    const level = dbz === null ? null : levelFor(dbz);
    if (level) {
      pixels.set(level.rgba, i);
      wet++;
    } else {
      pixels[i + 3] = 0;
    }
  }
  return wet;
}

/** LibreWXR's raw pixels. */
export function recolour(pixels: Uint8ClampedArray): number {
  return recolourBy(pixels, (i) => (pixels[i + 3] === 0 ? null : (pixels[i] & 127) - 32));
}
