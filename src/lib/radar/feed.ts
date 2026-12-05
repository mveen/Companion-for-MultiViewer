// Keeps the radar images of one view up to date. It does nothing while there is
// no target (window closed), so a hidden window costs no network or energy.
// No Svelte and no browser globals: covered by feed.test.ts.

import { imageUrl, latestObserved, MANIFEST_URL, parseManifest, type Frame } from "./frames";
import { mergeFrames, parseRainViewer, REAL_MANIFEST_URL } from "./rainviewer";

export const REFRESH_MS = 120_000;
export const RETRY_MS = 30_000;
const PARALLEL = 2;
// The service now and then drops a single request; one more try usually works.
const ATTEMPTS = 2;

/** `realPast`: take the past from RainViewer's radar, if it answers. */
export type Target = { lat: number; lon: number; zoom: number; realPast?: boolean };

export type FeedDeps<Image> = {
  fetchJson: (url: string, signal: AbortSignal) => Promise<unknown>;
  loadImage: (url: string, signal: AbortSignal, frame: Frame) => Promise<Image>;
  schedule: (run: () => void, ms: number) => () => void;
};

export type Problem = "list" | "images";

export type FeedState<Image> = {
  frames: Frame[];
  /** The zoom level the images were asked for. */
  zoom: number | null;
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
  return a === b || (!!a && !!b && a.lat === b.lat && a.lon === b.lon && a.zoom === b.zoom && !a.realPast === !b.realPast);
}

export function createFeed<Image>(deps: FeedDeps<Image>, onChange: (state: FeedState<Image>) => void) {
  let target: Target | null = null;
  let abort: AbortController | null = null;
  let cancelTimer: (() => void) | null = null;
  let state: FeedState<Image> = { frames: [], zoom: null, images: new Map(), problem: null };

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

  /** `null` when it keeps failing, or when the view was left meanwhile. */
  async function load(frame: Frame, wanted: Target, signal: AbortSignal): Promise<Image | null> {
    const url = imageUrl(frame, wanted.zoom, wanted.lat, wanted.lon);
    for (let attempt = 1; attempt <= ATTEMPTS && !signal.aborted; attempt++) {
      try {
        const image = await deps.loadImage(url, signal, frame);
        return signal.aborted ? null : image;
      } catch {
        // Try again, or give up.
      }
    }
    return null;
  }

  /**
   * The estimate's frames with RainViewer's radar for the past, but only after
   * its newest image really arrived. Otherwise the estimate stays as it was.
   */
  async function withRealPast(estimate: Frame[], wanted: Target, signal: AbortSignal) {
    const plain = { frames: estimate, extra: new Map<string, Image>() };
    try {
      const frames = mergeFrames(estimate, parseRainViewer(await deps.fetchJson(REAL_MANIFEST_URL, signal)));
      const newest = frames[latestObserved(frames)];
      if (!newest?.real || signal.aborted) return plain;
      const key = frameKey(newest, frames);
      const image = state.images.get(key) ?? (await load(newest, wanted, signal));
      return image === null ? plain : { frames, extra: new Map([[key, image]]) };
    } catch {
      return plain;
    }
  }

  async function refresh(wanted: Target) {
    const mine = new AbortController();
    abort = mine;
    let problem: Problem | null = null;
    try {
      let frames = parseManifest(await deps.fetchJson(MANIFEST_URL, mine.signal));
      if (mine.signal.aborted) return;
      if (frames.length === 0) throw new Error("no radar frames");
      let extra = new Map<string, Image>();
      if (wanted.realPast) ({ frames, extra } = await withRealPast(frames, wanted, mine.signal));
      if (mine.signal.aborted) return;
      const keys = new Set(frames.map((f) => frameKey(f, frames)));
      publish({ frames, images: new Map([...state.images, ...extra].filter(([key]) => keys.has(key))) });

      const queue = loadOrder(frames).filter((f) => !state.images.has(frameKey(f, frames)));
      const worker = async () => {
        for (let frame = queue.shift(); frame && !mine.signal.aborted; frame = queue.shift()) {
          const image = await load(frame, wanted, mine.signal);
          if (mine.signal.aborted) return;
          if (image === null) problem = "images";
          else publish({ images: new Map(state.images).set(frameKey(frame, frames), image) });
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
      publish({ zoom: next?.zoom ?? null, images: new Map(), problem: null, ...(next ? {} : { frames: [] }) });
      if (next) void refresh(next);
    },
  };
}
