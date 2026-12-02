// Drawing a rectangle on the screen. Pure functions, covered by region.test.ts.

export type Point = { x: number; y: number };
export type Region = { x: number; y: number; w: number; h: number };

/** Smallest area we accept (the core enforces the same minimum). */
export const MIN_REGION = { width: 200, height: 120 };

/** The rectangle between two corners, whichever way the mouse was dragged. */
export function regionFrom(a: Point, b: Point): Region {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    w: Math.abs(a.x - b.x),
    h: Math.abs(a.y - b.y),
  };
}

export function bigEnough(region: Region, min = MIN_REGION): boolean {
  return region.w >= min.width && region.h >= min.height;
}

/** Keeps a point inside a screen of the given size. */
export function clampPoint(point: Point, width: number, height: number): Point {
  return {
    x: Math.min(Math.max(point.x, 0), Math.max(width, 0)),
    y: Math.min(Math.max(point.y, 0), Math.max(height, 0)),
  };
}
