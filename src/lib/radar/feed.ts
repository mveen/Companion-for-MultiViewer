// Keeps the radar images of one view up to date. It does nothing while there is
// no target (window closed), so a hidden window costs no network or energy.
// No Svelte and no browser globals: covered by feed.test.ts.

import { imageUrl, latestObserved, MANIFEST_URL, parseManifest, type Frame } from "./frames";

export const REFRESH_MS = 120_000;
export const RETRY_MS = 30_000;
const PARALLEL = 2;
// The service now and then drops a single request; one more try usually works.
const ATTEMPTS = 2;

export type Target = { lat: number; lon: number; zoom: number };

export type FeedDeps<Image> = {
  fetchJson: (url: string, signal: AbortSignal) => Promise<unknown>;
  loadImage: (url: string, signal: AbortSignal) => Promise<Image>;
  schedule: (run: () => void, ms: number) => () => void;
};

export type Problem = "list" | "images";

export type FeedState<Image> = {
  frames: Frame[];
  /** Loaded images, by `Frame` key (see `frameKey`). */
  images: Map<string, Image>;
  /** What went wrong last time: no frame list at all, or only some images (older ones stay). */
  problem: Problem | null;
};

/** Forecast images are recalculated after every new observation, so they expire with it. */
export function frameKey(frame: Frame, frames: readonly Frame[]): string {
  return frame.forecast ? `${frame.path}@${frames[latestObserved(frames)]?.time}` : frame.path;
}

/** Load order: now first, then the forecast, then history from new to old. */
export function loadOrder(frames: readonly Frame[]): Frame[] {
  const now = latestObserved(frames);
  if (now < 0) return [];
  return [frames[now], ...frames.slice(now + 1), ...frames.slice(0, now).reverse()];
}

function sameTarget(a: Target | null, b: Target | null): boolean {
  return a === b || (!!a && !!b && a.lat === b.lat && a.lon === b.lon && a.zoom === b.zoom);
}

export function createFeed<Image>(deps: FeedDeps<Image>, onChange: (state: FeedState<Image>) => void) {
  let target: Target | null = null;
  let abort: AbortController | null = null;
  let cancelTimer: (() => void) | null = null;
  let state: FeedState<Image> = { frames: [], images: new Map(), problem: null };

  function publish(patch: Partial<FeedState<Image>>) {
    state = { ...state, ...patch };
    onChange(state);
  }

  function halt() {
    abort?.abort();
    abort = null;
    cancelTimer?.();
    cancelTimer = null;
  }

  async function refresh(wanted: Target) {
    const mine = new AbortController();
    abort = mine;
    let problem: Problem | null = null;
    try {
      const frames = parseManifest(await deps.fetchJson(MANIFEST_URL, mine.signal));
      if (mine.signal.aborted) return;
      if (frames.length === 0) throw new Error("no radar frames");
      const keys = new Set(frames.map((f) => frameKey(f, frames)));
      publish({ frames, images: new Map([...state.images].filter(([key]) => keys.has(key))) });

      const queue = loadOrder(frames).filter((f) => !state.images.has(frameKey(f, frames)));
      const worker = async () => {
        for (let frame = queue.shift(); frame && !mine.signal.aborted; frame = queue.shift()) {
          const url = imageUrl(frame, wanted.zoom, wanted.lat, wanted.lon);
          for (let attempt = 1; attempt <= ATTEMPTS && !mine.signal.aborted; attempt++) {
            try {
              const image = await deps.loadImage(url, mine.signal);
              if (mine.signal.aborted) return;
              publish({ images: new Map(state.images).set(frameKey(frame, frames), image) });
              break;
            } catch {
              if (attempt === ATTEMPTS) problem = "images";
            }
          }
        }
      };
      await Promise.all(Array.from({ length: PARALLEL }, worker));
    } catch {
      problem = "list";
    }
    if (mine.signal.aborted) return;
    publish({ problem });
    cancelTimer = deps.schedule(() => void refresh(wanted), problem ? RETRY_MS : REFRESH_MS);
  }

  return {
    /** `null` stops everything. A new view drops the images of the old one. */
    setTarget(next: Target | null) {
      if (sameTarget(target, next)) return;
      halt();
      target = next;
      publish({ images: new Map(), problem: null, ...(next ? {} : { frames: [] }) });
      if (next) void refresh(next);
    },
  };
}
