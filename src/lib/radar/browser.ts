// The browser side of the radar feed: network, decoding and recolouring.
import type { FeedDeps } from "./feed";
import { IMAGE_SIZE } from "./geo";
import type { Frame } from "./frames";
import { recolour } from "./palette";
import { recolourRainViewer } from "./rainviewer";

export type RadarImage = { canvas: HTMLCanvasElement; wet: number };

const TIMEOUT_MS = 15_000;

async function get(url: string, signal: AbortSignal): Promise<Response> {
  const limit = new AbortController();
  const stop = () => limit.abort();
  signal.addEventListener("abort", stop);
  const timer = setTimeout(stop, TIMEOUT_MS);
  try {
    const response = await fetch(url, { signal: limit.signal, referrerPolicy: "no-referrer" });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    // Read the whole body while the time limit still applies.
    return new Response(await response.blob(), { headers: response.headers });
  } finally {
    clearTimeout(timer);
    signal.removeEventListener("abort", stop);
  }
}

async function loadImage(url: string, signal: AbortSignal, frame: Frame): Promise<RadarImage> {
  const blob = await (await get(url, signal)).blob();
  const bitmap = await createImageBitmap(blob, { premultiplyAlpha: "none", colorSpaceConversion: "none" });
  try {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = IMAGE_SIZE;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) throw new Error("no canvas");
    context.drawImage(bitmap, 0, 0, IMAGE_SIZE, IMAGE_SIZE);
    const data = context.getImageData(0, 0, IMAGE_SIZE, IMAGE_SIZE);
    const wet = (frame.real ? recolourRainViewer : recolour)(data.data);
    context.putImageData(data, 0, 0);
    return { canvas, wet };
  } finally {
    bitmap.close();
  }
}

export const browserDeps: FeedDeps<RadarImage> = {
  fetchJson: async (url, signal) => (await get(url, signal)).json(),
  loadImage,
  schedule: (run, ms) => {
    const timer = setTimeout(run, ms);
    return () => clearTimeout(timer);
  },
};
