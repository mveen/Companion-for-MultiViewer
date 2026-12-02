import { describe, expect, it } from "vitest";
import { nextSize } from "./resize";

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
