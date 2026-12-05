// Web Mercator sums for the radar window. Pure functions, covered by geo.test.ts.
// A centred radar image at zoom z covers exactly the area of one standard map
// tile of zoom z: 1/2^z of the world's width, whatever its size in pixels.
// MapLibre draws the world 512·2^zoom pixels wide.

const EARTH_CIRCUMFERENCE_M = 40_075_016.686;
const MAP_TILE = 512;

/** Radar images are this many pixels square. */
export const IMAGE_SIZE = 512;
export const IMAGE_ZOOM_MIN = 3;
/** The radar data has about 1 km detail; a finer image adds nothing. */
export const IMAGE_ZOOM_MAX = 9;

export const RANGES_KM = [25, 50, 150] as const;
export type RangeKm = (typeof RANGES_KM)[number];

/** Distance rings drawn for a range: the outer one is the range itself. */
export function ringsFor(range: RangeKm): number[] {
  if (range === 25) return [5, 10, 25];
  if (range === 50) return [10, 25, 50];
  return [50, 100, 150];
}

function metersPerPixel(lat: number, mapZoom: number): number {
  return (EARTH_CIRCUMFERENCE_M * Math.cos((lat * Math.PI) / 180)) / (MAP_TILE * 2 ** mapZoom);
}

/** MapLibre zoom at which `range` km fits from the centre to the nearest edge. */
export function mapZoomFor(lat: number, range: number, width: number, height: number): number {
  const radiusPx = (Math.max(1, Math.min(width, height)) / 2) * 0.94;
  return Math.log2((metersPerPixel(lat, 0) * radiusPx) / (range * 1000));
}

/** On-screen radius in CSS pixels of a circle of `km` around the centre. */
export function radiusPx(lat: number, km: number, mapZoom: number): number {
  return (km * 1000) / metersPerPixel(lat, mapZoom);
}

export type ImagePlacement = { zoom: number; size: number; left: number; top: number };

/**
 * Which radar image to ask for, and where to draw it so it lines up with the map.
 * Both are centred on the circuit. The most detailed image that still covers the
 * whole window is used.
 */
export function placeImage(mapZoom: number, width: number, height: number): ImagePlacement {
  const longest = Math.max(1, width, height);
  const wanted = Math.floor(mapZoom + Math.log2(IMAGE_SIZE / longest));
  const zoom = Math.min(IMAGE_ZOOM_MAX, Math.max(IMAGE_ZOOM_MIN, wanted));
  return placeAt(mapZoom, zoom, width, height);
}

/** Where an image of a given zoom level belongs on the map. */
export function placeAt(mapZoom: number, zoom: number, width: number, height: number): ImagePlacement {
  const size = MAP_TILE * 2 ** (mapZoom - zoom);
  return { zoom, size, left: (width - size) / 2, top: (height - size) / 2 };
}
