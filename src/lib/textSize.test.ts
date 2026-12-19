import { describe, expect, it } from "vitest";
import { fixedLayoutFor } from "./sectors";
import {
  FOLLOWS_WINDOW_DEFAULT,
  followsWindow,
  normalizeFollows,
  normalizeTextSize,
  TEXT_SIZE_DEFAULT,
  TEXT_SIZE_MAX,
  TEXT_SIZE_MIN,
  textKind,
} from "./textSize";

describe("text size", () => {
  it("defaults to 14 px and stays within its limits", () => {
    expect(TEXT_SIZE_DEFAULT).toBe(14);
    expect(normalizeTextSize(undefined)).toBe(14);
    expect(normalizeTextSize("20")).toBe(14);
    expect(normalizeTextSize(NaN)).toBe(14);
    expect(normalizeTextSize(1)).toBe(TEXT_SIZE_MIN);
    expect(normalizeTextSize(500)).toBe(TEXT_SIZE_MAX);
    expect(normalizeTextSize(15.6)).toBe(16);
  });

  it("treats all my driver windows as one kind", () => {
    expect(textKind("driver1")).toBe("driver");
    expect(textKind("driver4")).toBe("driver");
    expect(textKind("racecontrol")).toBe("racecontrol");
  });

  it("keeps the broadcast overlays following the window and gives list windows the fixed size", () => {
    const choices = normalizeFollows(undefined);
    expect(followsWindow(choices, "racecontrol")).toBe(true);
    expect(followsWindow(choices, "crash")).toBe(true);
    expect(followsWindow(choices, "sectors")).toBe(true);
    expect(followsWindow(choices, "driver2")).toBe(false);
    expect(followsWindow(choices, "battles")).toBe(false);
    expect(followsWindow(choices, "moments")).toBe(false);
    expect(followsWindow(choices, "radar")).toBe(false);
    // A window that came later and is not listed yet.
    expect(followsWindow(choices, "quali")).toBe(false);
  });

  it("uses the user's choice", () => {
    const choices = normalizeFollows({ driver: true, racecontrol: false, quali: true });
    expect(followsWindow(choices, "driver3")).toBe(true);
    expect(followsWindow(choices, "racecontrol")).toBe(false);
    expect(followsWindow(choices, "quali")).toBe(true);
  });

  it("drops garbage", () => {
    expect(normalizeFollows({ driver: "yes", "Bad Key": true, __proto__x: true })).toEqual(normalizeFollows(null));
    expect(normalizeFollows([true])).toEqual(normalizeFollows(null));
    const many = Object.fromEntries(Array.from({ length: 50 }, (_, i) => [`w${"a".repeat(i % 19)}${String.fromCharCode(97 + (i % 26))}x`, true]));
    expect(Object.keys(normalizeFollows(many)).length).toBeLessThanOrEqual(Object.keys(FOLLOWS_WINDOW_DEFAULT).length + 20);
  });
});

describe("fixedLayoutFor", () => {
  it("keeps the cells the same size whatever the window", () => {
    const small = fixedLayoutFor(20, 300, 14);
    const big = fixedLayoutFor(20, 1200, 14);
    expect(small.cell).toBe(big.cell);
    expect(small.cell).toBe(33);
    expect(small.head).toBe(35);
  });

  it("fills the width and wraps the rest", () => {
    const layout = fixedLayoutFor(20, 300, 14);
    expect(layout.cols).toBe(8); // (300 - 12 + 3) / 36
    expect(layout.rows).toBe(2);
    expect(fixedLayoutFor(20, 2000, 14)).toMatchObject({ cols: 20, rows: 1 });
    expect(fixedLayoutFor(20, 10, 14).cols).toBe(1);
  });
});
