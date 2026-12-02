import { describe, expect, it } from "vitest";
import { isPlacing, placingFromEvent } from "./placing";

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
