import { describe, expect, it } from "vitest";
import { nextBounds, nextSize } from "./resize";

const min = { width: 100, height: 30 };

describe("nextSize", () => {
  it("grows and shrinks with the drag", () => {
    expect(nextSize({ width: 400, height: 60 }, 50, 20, min)).toEqual({ width: 450, height: 80 });
    expect(nextSize({ width: 400, height: 60 }, -50, -10, min)).toEqual({ width: 350, height: 50 });
  });

  it("never goes below the minimum", () => {
    expect(nextSize({ width: 400, height: 60 }, -1000, -1000, min)).toEqual(min);
  });

  it("rounds to whole pixels", () => {
    expect(nextSize({ width: 400, height: 60 }, 10.4, 10.6, min)).toEqual({ width: 410, height: 71 });
  });
});

describe("nextBounds", () => {
  const start = { x: 100, y: 100, width: 400, height: 300 };
  const min = { width: 200, height: 120 };

  it("moves only the right/bottom side for e, s and se", () => {
    expect(nextBounds(start, 50, 0, "e", min)).toEqual({ x: 100, y: 100, width: 450, height: 300 });
    expect(nextBounds(start, 0, -40, "s", min)).toEqual({ x: 100, y: 100, width: 400, height: 260 });
    expect(nextBounds(start, 30, 20, "se", min)).toEqual({ x: 100, y: 100, width: 430, height: 320 });
  });

  it("keeps the right/bottom side fixed for w, n and nw", () => {
    expect(nextBounds(start, -60, 0, "w", min)).toEqual({ x: 40, y: 100, width: 460, height: 300 });
    expect(nextBounds(start, 0, 50, "n", min)).toEqual({ x: 100, y: 150, width: 400, height: 250 });
    const b = nextBounds(start, 20, 30, "nw", min);
    expect(b.x + b.width).toBe(500);
    expect(b.y + b.height).toBe(400);
  });

  it("does not let the opposite side move when hitting the minimum", () => {
    expect(nextBounds(start, 1000, 1000, "nw", min)).toEqual({ x: 300, y: 280, width: 200, height: 120 });
    expect(nextBounds(start, -1000, -1000, "se", min)).toEqual({ x: 100, y: 100, width: 200, height: 120 });
  });

  it("handles the other two corners", () => {
    expect(nextBounds(start, 10, -10, "ne", min)).toEqual({ x: 100, y: 90, width: 410, height: 310 });
    expect(nextBounds(start, -10, 10, "sw", min)).toEqual({ x: 90, y: 100, width: 410, height: 310 });
  });
});
