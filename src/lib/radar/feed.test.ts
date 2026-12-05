import { describe, expect, it } from "vitest";
import { createFeed, frameKey, loadOrder, REFRESH_MS, RETRY_MS, type FeedState } from "./feed";
import { parseManifest } from "./frames";
import { REAL_MANIFEST_URL } from "./rainviewer";

const manifest = (latest: number) => ({
  radar: {
    past: [{ time: latest - 600, path: `/v2/radar/${latest - 600}` }, { time: latest, path: `/v2/radar/${latest}` }],
    nowcast: [{ time: latest + 600, path: "/v2/radar/ahead" }],
  },
});

function harness() {
  const log: string[] = [];
  const timers: Array<{ run: () => void; ms: number; cancelled: boolean }> = [];
  let latest = 1200;
  let broken = false;
  let realDown = false;
  const flaky = new Map<string, number>();
  let state: FeedState<string> = { frames: [], zoom: null, images: new Map(), problem: null };
  const feed = createFeed<string>(
    {
      fetchJson: async (url) => {
        if (url === REAL_MANIFEST_URL) {
          log.push("real list");
          if (realDown) throw new Error("offline");
          const past = [1800, 1200, 600, 0].map((ago) => ({ time: latest - ago, path: `/v2/radar/real${latest - ago}` }));
          return { radar: { past } };
        }
        log.push("list");
        if (broken) throw new Error("offline");
        return manifest(latest);
      },
      loadImage: async (url) => {
        log.push(url);
        for (const [part, left] of flaky) {
          if (left > 0 && url.includes(part)) {
            flaky.set(part, left - 1);
            throw new Error("dropped");
          }
        }
        return url;
      },
      schedule: (run, ms) => {
        const t = { run, ms, cancelled: false };
        timers.push(t);
        return () => (t.cancelled = true);
      },
    },
    (s) => (state = s),
  );
  const settle = () => new Promise((r) => setTimeout(r, 0));
  return { feed, log, timers, settle, state: () => state, advance: () => (latest += 600), drop: (part: string, times: number) => flaky.set(part, times), breakIt: (v: boolean) => (broken = v), breakReal: (v: boolean) => (realDown = v) };
}

const view = { lat: 50, lon: 5, zoom: 8 };

describe("radar feed", () => {
  it("does nothing without a target", async () => {
    const h = harness();
    h.feed.setTarget(null);
    await h.settle();
    expect(h.log).toEqual([]);
    expect(h.timers).toEqual([]);
  });

  it("loads every frame, newest observation first, and plans a refresh", async () => {
    const h = harness();
    h.feed.setTarget(view);
    await h.settle();
    expect(h.log[1]).toContain("/v2/radar/1200/");
    expect(h.state().images.size).toBe(3);
    expect(h.timers.at(-1)?.ms).toBe(REFRESH_MS);
  });

  it("only fetches what is new, including a recalculated forecast", async () => {
    const h = harness();
    h.feed.setTarget(view);
    await h.settle();
    h.log.length = 0;
    h.advance();
    h.timers.at(-1)!.run();
    await h.settle();
    expect(h.log.filter((l) => l !== "list").map((u) => u.split("/512/")[0].split("/radar/")[1])).toEqual(["1800", "ahead"]);
    expect(h.state().images.size).toBe(3);
  });

  it("keeps old images when the service is unreachable and retries sooner", async () => {
    const h = harness();
    h.feed.setTarget(view);
    await h.settle();
    h.breakIt(true);
    h.timers.at(-1)!.run();
    await h.settle();
    expect(h.state().problem).toBe("list");
    expect(h.state().images.size).toBe(3);
    expect(h.timers.at(-1)?.ms).toBe(RETRY_MS);
  });

  it("tries a dropped image once more before reporting it", async () => {
    const h = harness();
    h.drop("/radar/600/", 1);
    h.feed.setTarget(view);
    await h.settle();
    expect(h.state().problem).toBeNull();
    expect(h.state().images.size).toBe(3);
  });

  it("shows the rest when one image keeps failing, and retries it soon", async () => {
    const h = harness();
    h.drop("/radar/600/", 2);
    h.feed.setTarget(view);
    await h.settle();
    expect(h.state().problem).toBe("images");
    expect(h.state().images.size).toBe(2);
    expect(h.timers.at(-1)?.ms).toBe(RETRY_MS);
  });

  it("stops completely when the window closes", async () => {
    const h = harness();
    h.feed.setTarget(view);
    await h.settle();
    h.feed.setTarget(null);
    expect(h.timers.every((t) => t.cancelled)).toBe(true);
    expect(h.state().images.size).toBe(0);
  });

  it("ignores answers for a view that was already left", async () => {
    const h = harness();
    h.feed.setTarget(view);
    h.feed.setTarget({ ...view, zoom: 9 });
    await h.settle();
    expect([...h.state().images.values()].every((u) => u.includes("/512/9/"))).toBe(true);
    expect(h.timers).toHaveLength(1);
  });

  it("does not restart for the same view", async () => {
    const h = harness();
    h.feed.setTarget(view);
    h.feed.setTarget({ ...view });
    await h.settle();
    expect(h.log.filter((l) => l === "list")).toHaveLength(1);
  });

  it("takes the past from RainViewer when asked to", async () => {
    const h = harness();
    h.feed.setTarget({ ...view, realPast: true });
    await h.settle();
    expect(h.state().frames.map((f) => [f.time, !!f.real, f.forecast])).toEqual([
      [0, true, false], [600, true, false], [1200, true, false], [1800, false, true],
    ]);
    expect(h.state().images.size).toBe(4);
    // The newest radar image proves the service works before it replaces anything, and is not asked twice.
    expect(h.log.filter((l) => l.includes("real1200/"))).toEqual([
      "https://tilecache.rainviewer.com/v2/radar/real1200/512/7/50.0000/5.0000/2/0_0.png",
    ]);
  });

  it("falls back to the estimate when RainViewer's list fails", async () => {
    const h = harness();
    h.breakReal(true);
    h.feed.setTarget({ ...view, realPast: true });
    await h.settle();
    expect(h.state().frames.some((f) => f.real)).toBe(false);
    expect(h.state().images.size).toBe(3);
    expect(h.state().problem).toBeNull();
  });

  it("falls back to the estimate when RainViewer's images fail", async () => {
    const h = harness();
    h.drop("tilecache.rainviewer.com", 2);
    h.feed.setTarget({ ...view, realPast: true });
    await h.settle();
    expect(h.state().frames.some((f) => f.real)).toBe(false);
    expect(h.state().images.size).toBe(3);
  });

  it("never asks RainViewer for other circuits", async () => {
    const h = harness();
    h.feed.setTarget(view);
    await h.settle();
    expect(h.log).not.toContain("real list");
  });

  it("orders loading and expires forecasts", () => {
    const frames = parseManifest(manifest(1200));
    expect(loadOrder(frames).map((f) => f.time)).toEqual([1200, 1800, 600]);
    expect(frameKey(frames[2], frames)).toBe("/v2/radar/ahead@1200");
    expect(loadOrder([])).toEqual([]);
  });
});
