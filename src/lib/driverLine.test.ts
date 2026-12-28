import { describe, expect, it } from "vitest";
import type { DisplayMessage, Moment } from "./coreTypes";
import { fitView, gapChange, isLow, LINE_MIN_WIDTH, lineHeight, newPass, PANEL_MIN_HEIGHT, penaltyIn } from "./driverLine";
import { minSize } from "./windows";

const screen = { x: 0, y: 25, width: 1440, height: 875 };

describe("the size of a My driver window", () => {
  const panel = { x: 100, y: 200, width: 310, height: 440 };
  const line = { x: 100, y: 800, width: 640, height: lineHeight(640) };

  it("stays when it fits its view", () => {
    expect(fitView("panel", panel, screen)).toBeNull();
    expect(fitView("line", line, screen)).toBeNull();
    expect(fitView("line", { ...line, width: LINE_MIN_WIDTH, height: minSize("driver").height }, screen)).toBeNull();
    expect(fitView("panel", { ...panel, width: 260, height: PANEL_MIN_HEIGHT }, screen)).toBeNull();
  });
  it("becomes wide and low for a line, and keeps a wide window as wide", () => {
    expect(fitView("line", panel, screen)).toEqual({ ...panel, width: 640, height: lineHeight(640) });
    expect(fitView("line", { ...panel, width: 900 }, screen)).toMatchObject({ width: 900, height: lineHeight(900) });
  });
  it("gets the room its texts need", () => {
    expect(fitView("line", { ...line, width: 260 }, screen)).toMatchObject({ width: LINE_MIN_WIDTH });
  });
  it("may be made as low as one row, and stays so", () => {
    const low = { ...line, width: 526, height: 26 };
    expect(fitView("line", low, screen)).toBeNull();
    expect(isLow(low.height)).toBe(true);
    for (const width of [LINE_MIN_WIDTH, 640, 1400]) expect(isLow(lineHeight(width))).toBe(false);
  });
  it("becomes a panel that does not hang off the screen", () => {
    expect(fitView("panel", line, screen)).toEqual({ x: 100, y: 460, width: 310, height: 440 });
    expect(fitView("panel", line, null)).toEqual({ x: 100, y: 800, width: 310, height: 440 });
    // The browser means another screen: leave the place alone.
    expect(fitView("panel", { ...line, x: 2000 }, screen)).toMatchObject({ x: 2000, y: 800 });
  });
  it("settles after one step, at every width", () => {
    for (let width = 260; width <= 1400; width += 20) {
      const next = fitView("line", { x: 0, y: 30, width, height: 500 }, screen)!;
      expect(fitView("line", next, screen), String(width)).toBeNull();
      expect(next.height).toBeGreaterThanOrEqual(minSize("driver").height);
    }
  });
});

describe("news for the line", () => {
  const tag = (number: string) => ({ number, tla: number, colour: "" });
  const pass = (id: string, at: number, a: string, b: string, lap = 10): Moment => ({ id, at, lap, tag: "overtake", text: "", detected: true, drivers: [tag(a), tag(b)], position: 3 });
  const old = pass("a", 1, "44", "16");

  it("is an overtake by or on him that was not there before", () => {
    expect(newPass([old], [old, pass("b", 2, "1", "44")], "44", 10)?.id).toBe("b");
    expect(newPass([old], [old, pass("b", 2, "44", "1"), pass("c", 3, "44", "4")], "44", 10)?.id).toBe("c");
    expect(newPass([old], [old], "44", 10)).toBeNull();
    expect(newPass([old], [old, pass("b", 2, "1", "16")], "44", 10)).toBeNull();
  });
  it("is not one from laps ago, that comes along with a jump", () => {
    expect(newPass([], [old], "44", 30)).toBeNull();
  });

  const message = (kind: DisplayMessage["kind"], text: string): DisplayMessage => ({ utc: "", lap: 3, message: text, kind, drivers: [tag("44")] });
  it("is a penalty for him", () => {
    expect(penaltyIn(message("timePenalty", "10 SECOND TIME PENALTY FOR CAR 44 (HAM)"), "44")).toEqual({ kind: "seconds", seconds: 10 });
    expect(penaltyIn(message("driveThroughPenalty", "DRIVE THROUGH PENALTY FOR CAR 44 (HAM)"), "44")).toEqual({ kind: "driveThrough" });
    expect(penaltyIn(message("stopGoPenalty", ""), "44")).toEqual({ kind: "stopGo" });
    expect(penaltyIn(message("timePenalty", "10 SECOND TIME PENALTY"), "16")).toBeNull();
    expect(penaltyIn(message("penaltyServed", "5 SECOND TIME PENALTY SERVED"), "44")).toBeNull();
  });
});

it("shows how a gap changes", () => {
  expect([0.32, -0.1, 0.04, undefined].map(gapChange)).toEqual(["−0.3", "+0.1", "±0.0", ""]);
});
