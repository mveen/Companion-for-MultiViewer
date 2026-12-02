import { describe, expect, it } from "vitest";
import { bigEnough, clampPoint, MIN_REGION, regionFrom } from "./region";

describe("regionFrom", () => {
  it("works in every drag direction", () => {
    const expected = { x: 100, y: 200, w: 300, h: 150 };
    expect(regionFrom({ x: 100, y: 200 }, { x: 400, y: 350 })).toEqual(expected);
    expect(regionFrom({ x: 400, y: 350 }, { x: 100, y: 200 })).toEqual(expected);
    expect(regionFrom({ x: 400, y: 200 }, { x: 100, y: 350 })).toEqual(expected);
    expect(regionFrom({ x: 100, y: 350 }, { x: 400, y: 200 })).toEqual(expected);
  });

  it("gives an empty area for a click without dragging", () => {
    expect(regionFrom({ x: 5, y: 5 }, { x: 5, y: 5 })).toEqual({ x: 5, y: 5, w: 0, h: 0 });
  });
});

describe("bigEnough", () => {
  it("accepts exactly the minimum and anything larger", () => {
    expect(bigEnough({ x: 0, y: 0, w: MIN_REGION.width, h: MIN_REGION.height })).toBe(true);
    expect(bigEnough({ x: 0, y: 0, w: 900, h: 700 })).toBe(true);
  });

  it("rejects an area that is too narrow, too low or empty", () => {
    expect(bigEnough({ x: 0, y: 0, w: MIN_REGION.width - 1, h: 500 })).toBe(false);
    expect(bigEnough({ x: 0, y: 0, w: 500, h: MIN_REGION.height - 1 })).toBe(false);
    expect(bigEnough({ x: 0, y: 0, w: 0, h: 0 })).toBe(false);
  });

  it("uses a custom minimum when given", () => {
    expect(bigEnough({ x: 0, y: 0, w: 50, h: 50 }, { width: 40, height: 40 })).toBe(true);
  });
});

describe("clampPoint", () => {
  it("keeps points inside the screen", () => {
    expect(clampPoint({ x: -10, y: 5 }, 1440, 900)).toEqual({ x: 0, y: 5 });
    expect(clampPoint({ x: 2000, y: 1200 }, 1440, 900)).toEqual({ x: 1440, y: 900 });
    expect(clampPoint({ x: 300, y: 400 }, 1440, 900)).toEqual({ x: 300, y: 400 });
  });

  it("does not break on a zero or negative screen size", () => {
    expect(clampPoint({ x: 5, y: 5 }, 0, -3)).toEqual({ x: 0, y: 0 });
  });
});
