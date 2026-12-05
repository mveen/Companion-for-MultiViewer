import { describe, expect, it } from "vitest";
import { circuitByKey } from "./circuits";
import { createOutlookFeed, OUTLOOK_REFRESH_MS, OUTLOOK_RETRY_MS, type OutlookState } from "./outlookFeed";

const spa = circuitByKey(7)!;
const answer = { minutely_15: { time: [900, 1800], precipitation_icon_seamless: [0, 1] }, hourly: { time: [3600] } };

function harness() {
  const urls: string[] = [];
  const timers: Array<{ run: () => void; ms: number; cancelled: boolean }> = [];
  let broken = false;
  let state: OutlookState = { outlook: null, fetchedAt: null, failed: false };
  const feed = createOutlookFeed(
    {
      fetchJson: async (url) => {
        urls.push(url);
        if (broken) throw new Error("HTTP 429");
        return answer;
      },
      schedule: (run, ms) => {
        const t = { run, ms, cancelled: false };
        timers.push(t);
        return () => (t.cancelled = true);
      },
      now: () => 5000,
    },
    (s) => (state = s),
  );
  const settle = () => new Promise((r) => setTimeout(r, 0));
  return { feed, urls, timers, settle, state: () => state, breakIt: () => (broken = true) };
}

describe("outlook feed", () => {
  it("asks nothing without a circuit", async () => {
    const h = harness();
    h.feed.setTarget(null);
    await h.settle();
    expect(h.urls).toEqual([]);
  });

  it("fetches once per circuit and plans a calm refresh", async () => {
    const h = harness();
    h.feed.setTarget(spa);
    h.feed.setTarget({ ...spa });
    await h.settle();
    expect(h.urls).toHaveLength(1);
    expect(h.state().fetchedAt).toBe(5000);
    expect(h.timers.at(-1)?.ms).toBe(OUTLOOK_REFRESH_MS);
  });

  it("keeps the old outlook when a refresh fails", async () => {
    const h = harness();
    h.feed.setTarget(spa);
    await h.settle();
    h.breakIt();
    h.timers.at(-1)!.run();
    await h.settle();
    expect(h.state().failed).toBe(true);
    expect(h.state().outlook).not.toBeNull();
    expect(h.timers.at(-1)?.ms).toBe(OUTLOOK_RETRY_MS);
  });

  it("drops everything on another circuit or a closed window", async () => {
    const h = harness();
    h.feed.setTarget(spa);
    h.feed.setTarget(circuitByKey(14));
    await h.settle();
    expect(h.timers).toHaveLength(1);
    h.feed.setTarget(null);
    expect(h.state().outlook).toBeNull();
    expect(h.timers.every((t) => t.cancelled)).toBe(true);
  });
});
