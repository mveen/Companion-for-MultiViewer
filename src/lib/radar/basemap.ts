// The dark base map under the radar: MapLibre with OpenFreeMap (OpenStreetMap data).
// Loaded only when the radar window is first opened.
import "maplibre-gl/dist/maplibre-gl.css";
import workerUrl from "maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url";

import { createMapHealth } from "./mapHealth";

const STYLE = "https://tiles.openfreemap.org/styles/dark";

export type Basemap = {
  show(lat: number, lon: number, zoom: number): void;
  /** Load style and tiles again after something failed. */
  retry(): void;
  remove(): void;
};

export async function createBasemap(
  container: HTMLElement,
  view: { lat: number; lon: number; zoom: number },
  onStatus: (failed: boolean) => void,
): Promise<Basemap> {
  const maplibre = await import("maplibre-gl");
  maplibre.setWorkerUrl(workerUrl);
  const map = new maplibre.Map({
    container,
    style: STYLE,
    center: [view.lon, view.lat],
    zoom: view.zoom,
    interactive: false,
    // Credits are written by the window itself, so they stay readable when small.
    attributionControl: false,
    fadeDuration: 0,
  });
  const health = createMapHealth(onStatus);
  map.on("error", () => health.error());
  map.on("idle", () => health.idle(map.isStyleLoaded() === true));
  // The map only draws when something changes. In testing, a finished map that
  // had drawn stayed blank on screen until it drew once more, so draw it again
  // shortly after it has settled.
  let timers: ReturnType<typeof setTimeout>[] = [];
  const clear = () => timers.forEach(clearTimeout);
  const drawAgain = () => {
    clear();
    timers = [500, 2500].map((ms) => setTimeout(() => map.triggerRepaint(), ms));
  };
  map.once("idle", drawAgain);
  return {
    show(lat, lon, zoom) {
      map.resize();
      map.jumpTo({ center: [lon, lat], zoom });
      map.once("idle", drawAgain);
    },
    retry() {
      health.retry();
      map.setStyle(STYLE, { diff: false });
      map.once("idle", drawAgain);
    },
    remove() {
      clear();
      map.remove();
    },
  };
}
