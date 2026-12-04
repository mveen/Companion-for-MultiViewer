import { describe, expect, it } from "vitest";
import { IMAGE_SIZE, IMAGE_ZOOM_MAX, IMAGE_ZOOM_MIN, mapZoomFor, placeImage, radiusPx, RANGES_KM, ringsFor } from "./geo";

describe("radar geometry", () => {
  it("fits the range inside the window", () => {
    for (const range of RANGES_KM) {
      const zoom = mapZoomFor(50.4, range, 600, 400);
      expect(radiusPx(50.4, range, zoom)).toBeCloseTo(188, 5);
    }
  });

  it("uses a known scale at the equator", () => {
    // MapLibre zoom 0: the whole 40,075 km circumference in 512 pixels.
    expect(radiusPx(0, 40_075.016686, 0)).toBeCloseTo(512, 5);
  });

  it("draws the image at the map's scale, centred, covering the window", () => {
    for (const [w, h] of [[240, 240], [520, 480], [900, 400], [1600, 1200]]) {
      for (const range of RANGES_KM) {
        for (const lat of [0, 25, 52, -37]) {
          const zoom = mapZoomFor(lat, range, w, h);
          const p = placeImage(zoom, w, h);
          expect(p.zoom).toBeGreaterThanOrEqual(IMAGE_ZOOM_MIN);
          expect(p.zoom).toBeLessThanOrEqual(IMAGE_ZOOM_MAX);
          // One image pixel at tile zoom z covers 2^(mapZoom+1-z) screen pixels.
          expect(p.size).toBeCloseTo(IMAGE_SIZE * 2 ** (zoom + 1 - p.zoom), 6);
          expect(p.size).toBeGreaterThanOrEqual(Math.max(w, h) - 1e-6);
          expect(p.left + p.size / 2).toBeCloseTo(w / 2, 6);
          expect(p.top + p.size / 2).toBeCloseTo(h / 2, 6);
        }
      }
    }
  });

  it("has three rings ending at the range", () => {
    for (const range of RANGES_KM) {
      const rings = ringsFor(range);
      expect(rings).toHaveLength(3);
      expect(rings[2]).toBe(range);
    }
  });
});
