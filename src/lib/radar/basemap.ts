// The dark base map under the radar: MapLibre with OpenFreeMap (OpenStreetMap data).
// Loaded only when the radar window is first opened.
import "maplibre-gl/dist/maplibre-gl.css";
import workerUrl from "maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url";

const STYLE = "https://tiles.openfreemap.org/styles/dark";

export type Basemap = { show(lat: number, lon: number, zoom: number): void; remove(): void };

export async function createBasemap(
  container: HTMLElement,
  view: { lat: number; lon: number; zoom: number },
  onProblem: () => void,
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
  map.on("error", onProblem);
  return {
    show(lat, lon, zoom) {
      map.resize();
      map.jumpTo({ center: [lon, lat], zoom });
    },
    remove: () => map.remove(),
  };
}
