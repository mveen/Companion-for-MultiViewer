import { describe, expect, it } from "vitest";
import { isPlacing, placingFromEvent, unlocksOnPress } from "./placing";

describe("isPlacing", () => {
  it("finds the label in the list", () => {
    expect(isPlacing(["crash"], "crash")).toBe(true);
    expect(isPlacing(["crash", "racecontrol"], "racecontrol")).toBe(true);
    expect(isPlacing(["crash"], "racecontrol")).toBe(false);
    expect(isPlacing([], "crash")).toBe(false);
  });
  it("treats rubbish as not placing", () => {
    expect(isPlacing(null, "crash")).toBe(false);
    expect(isPlacing("crash", "crash")).toBe(false);
    expect(isPlacing({ crash: true }, "crash")).toBe(false);
  });
});

describe("placingFromEvent", () => {
  it("returns the state for the right window only", () => {
    expect(placingFromEvent({ label: "crash", placing: true }, "crash")).toBe(true);
    expect(placingFromEvent({ label: "crash", placing: false }, "crash")).toBe(false);
    expect(placingFromEvent({ label: "racecontrol", placing: true }, "crash")).toBeNull();
  });
  it("ignores malformed payloads", () => {
    expect(placingFromEvent(null, "crash")).toBeNull();
    expect(placingFromEvent("crash", "crash")).toBeNull();
    expect(placingFromEvent({ label: "crash" }, "crash")).toBeNull();
    expect(placingFromEvent({ label: "crash", placing: "yes" }, "crash")).toBeNull();
  });
});

describe("unlocksOnPress", () => {
  it("unlocks a locked window with the main button only", () => {
    expect(unlocksOnPress(0, false)).toBe(true);
    expect(unlocksOnPress(1, false)).toBe(false);
    expect(unlocksOnPress(2, false)).toBe(false);
  });
  it("does nothing while already unlocked", () => {
    expect(unlocksOnPress(0, true)).toBe(false);
  });
});
