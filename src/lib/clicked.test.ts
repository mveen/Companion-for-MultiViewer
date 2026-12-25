import { describe, expect, it } from "vitest";
import { clickedSlot } from "./clicked";

describe("the My driver window that shows the clicked driver", () => {
  const drivers = ["44", "16", "", ""];
  it("is the first open one", () => {
    expect(clickedSlot("1", drivers, [true, true, false, false])).toBe(0);
    expect(clickedSlot("1", drivers, [false, true, false, false])).toBe(1);
  });
  it("is an open one without a driver, if there is one", () => {
    expect(clickedSlot("1", drivers, [true, true, true, false])).toBe(2);
  });
  it("is none when an open window has him already", () => {
    expect(clickedSlot("16", drivers, [true, true, false, false])).toBeNull();
    expect(clickedSlot("16", drivers, [true, false, false, false])).toBe(0);
  });
  it("is a panel rather than a line, also when a line has him already", () => {
    const views = ["line", "panel", "panel", "panel"] as const;
    expect(clickedSlot("1", drivers, [true, true, false, false], views)).toBe(1);
    expect(clickedSlot("44", drivers, [true, true, false, false], views)).toBe(1);
    expect(clickedSlot("16", drivers, [true, true, false, false], views)).toBeNull();
  });
  it("is a line when no panel is open", () => {
    const views = ["line", "panel", "panel", "panel"] as const;
    expect(clickedSlot("1", drivers, [true, false, false, false], views)).toBe(0);
    expect(clickedSlot("44", drivers, [true, false, false, false], views)).toBeNull();
  });
  it("is none without a click or an open window", () => {
    expect(clickedSlot(null, drivers, [true, true, true, true])).toBeNull();
    expect(clickedSlot("1", drivers, [false, false, false, false])).toBeNull();
  });
});
