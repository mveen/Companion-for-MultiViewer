import { describe, expect, it } from "vitest";
import { fitFontSize } from "./fit";

describe("fitFontSize", () => {
  it("returns the largest size that fits", () => {
    for (const limit of [10, 11, 17, 42, 99, 100]) {
      expect(fitFontSize({ min: 10, max: 100, fits: (px) => px <= limit })).toBe(limit);
    }
  });

  it("returns max when everything fits", () => {
    expect(fitFontSize({ min: 10, max: 80, fits: () => true })).toBe(80);
  });

  it("returns min when nothing fits", () => {
    expect(fitFontSize({ min: 12, max: 80, fits: () => false })).toBe(12);
  });

  it("handles max below or equal to min", () => {
    expect(fitFontSize({ min: 20, max: 20, fits: () => true })).toBe(20);
    expect(fitFontSize({ min: 20, max: 5, fits: () => true })).toBe(20);
    expect(fitFontSize({ min: 20, max: NaN, fits: () => true })).toBe(20);
  });

  it("uses whole pixels and few measurements", () => {
    let calls = 0;
    const size = fitFontSize({
      min: 8,
      max: 200,
      fits: (px) => {
        calls++;
        return px <= 63;
      },
    });
    expect(size).toBe(63);
    expect(calls).toBeLessThanOrEqual(10);
  });
});
