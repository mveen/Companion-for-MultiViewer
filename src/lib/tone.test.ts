import { describe, expect, it } from "vitest";
import { messageTone, trackTone, type TrackState } from "./tone";

describe("trackTone", () => {
  const cases: [TrackState, string][] = [
    ["allClear", "green"],
    ["yellow", "yellow"],
    ["safetyCar", "orange"],
    ["virtualSafetyCar", "orange"],
    ["virtualSafetyCarEnding", "orange"],
    ["red", "red"],
    ["unknown", "neutral"],
  ];
  it.each(cases)("%s -> %s", (track, tone) => {
    expect(trackTone(track)).toBe(tone);
  });
});

describe("messageTone", () => {
  it("colours flags from real MultiViewer messages", () => {
    expect(messageTone({ flag: "YELLOW", category: "Flag" })).toBe("yellow");
    expect(messageTone({ flag: "DOUBLE YELLOW", category: "Flag" })).toBe("yellow");
    expect(messageTone({ flag: "RED", category: "Flag" })).toBe("red");
    expect(messageTone({ flag: "CLEAR", category: "Flag" })).toBe("green");
    expect(messageTone({ flag: "GREEN", category: "Flag" })).toBe("green");
    expect(messageTone({ flag: "OPEN", category: "Flag" })).toBe("green");
    expect(messageTone({ flag: "BLUE", category: "Flag" })).toBe("blue");
    expect(messageTone({ flag: "BLACK AND WHITE", category: "Flag" })).toBe("bw");
    expect(messageTone({ flag: "CHEQUERED", category: "Flag" })).toBe("bw");
  });

  it("treats black-and-orange as orange, not black", () => {
    expect(messageTone({ flag: "BLACK AND ORANGE" })).toBe("orange");
  });

  it("uses orange for safety car messages", () => {
    expect(messageTone({ category: "SafetyCar" })).toBe("orange");
    expect(messageTone({ category: "SafetyCar", flag: null })).toBe("orange");
  });

  it("falls back to neutral for everything else", () => {
    expect(messageTone({ category: "Other" })).toBe("neutral");
    expect(messageTone({ flag: "DISABLED", category: "Other" })).toBe("neutral");
    expect(messageTone({ flag: "CLOSED", category: "Other" })).toBe("neutral");
    expect(messageTone({})).toBe("neutral");
    expect(messageTone({ flag: null, category: null })).toBe("neutral");
  });

  it("ignores letter case", () => {
    expect(messageTone({ flag: "yellow" })).toBe("yellow");
    expect(messageTone({ category: "safetycar" })).toBe("orange");
  });
});
