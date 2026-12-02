import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DisplayQueue } from "./displayQueue";

function setup(showMs = 4000, maxQueued = 5) {
  const log: Array<string | null> = [];
  let duration = showMs;
  const queue = new DisplayQueue<string>({
    showMs: () => duration,
    gapMs: 500,
    maxQueued,
    onChange: (item) => log.push(item),
  });
  return { queue, log, setDuration: (ms: number) => (duration = ms) };
}

describe("DisplayQueue", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("shows an item at once and hides it after the display time", () => {
    const { queue, log } = setup();
    queue.push("a");
    expect(log).toEqual(["a"]);
    vi.advanceTimersByTime(3999);
    expect(log).toEqual(["a"]);
    vi.advanceTimersByTime(1);
    expect(log).toEqual(["a", null]);
    vi.advanceTimersByTime(10_000);
    expect(log).toEqual(["a", null]);
  });

  it("shows waiting items one after the other with a pause", () => {
    const { queue, log } = setup();
    queue.push("a");
    queue.push("b");
    queue.push("c");
    vi.advanceTimersByTime(4000 + 500);
    expect(log).toEqual(["a", null, "b"]);
    vi.advanceTimersByTime(4000 + 500);
    expect(log).toEqual(["a", null, "b", null, "c"]);
    vi.advanceTimersByTime(4000);
    expect(log).toEqual(["a", null, "b", null, "c", null]);
  });

  it("shows a new item immediately once everything is idle again", () => {
    const { queue, log } = setup();
    queue.push("a");
    vi.advanceTimersByTime(4000 + 500);
    queue.push("b");
    expect(log).toEqual(["a", null, "b"]);
  });

  it("drops the oldest waiting items beyond the limit", () => {
    const { queue, log } = setup(1000, 2);
    ["a", "b", "c", "d", "e"].forEach((x) => queue.push(x));
    vi.advanceTimersByTime(60_000);
    expect(log.filter((x) => x !== null)).toEqual(["a", "d", "e"]);
  });

  it("uses the current display time for every item", () => {
    const { queue, log, setDuration } = setup(4000);
    queue.push("a");
    queue.push("b");
    setDuration(1000);
    vi.advanceTimersByTime(4000 + 500);
    expect(log).toEqual(["a", null, "b"]);
    vi.advanceTimersByTime(1000);
    expect(log).toEqual(["a", null, "b", null]);
  });

  it("clear hides and forgets the queue", () => {
    const { queue, log } = setup();
    queue.push("a");
    queue.push("b");
    queue.clear();
    expect(log).toEqual(["a", null]);
    vi.advanceTimersByTime(60_000);
    expect(log).toEqual(["a", null]);
    queue.push("c");
    expect(log).toEqual(["a", null, "c"]);
  });

  it("clear when idle does nothing", () => {
    const { queue, log } = setup();
    queue.clear();
    expect(log).toEqual([]);
  });
});
