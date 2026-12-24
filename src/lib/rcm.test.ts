import { describe, expect, it } from "vitest";
import { readableColour, segments, splitMessage } from "./rcm";

describe("splitMessage", () => {
  it("removes FIA STEWARDS and breaks at the dash", () => {
    expect(
      splitMessage(
        "FIA STEWARDS: DRIVE THROUGH PENALTY FOR CAR 43 (COL) - YELLOW FLAG INFRINGEMENT (15:10:00)",
      ),
    ).toEqual(["DRIVE THROUGH PENALTY FOR CAR 43 (COL)", "YELLOW FLAG INFRINGEMENT (15:10:00)"]);
  });

  it("breaks messages that have no prefix", () => {
    expect(splitMessage("CAR 41 (LIN) TIME 1:31.500 DELETED - TRACK LIMITS AT TURN 3 LAP 6 15:30:00")).toEqual([
      "CAR 41 (LIN) TIME 1:31.500 DELETED",
      "TRACK LIMITS AT TURN 3 LAP 6 15:30:00",
    ]);
  });

  it("only breaks at the first dash", () => {
    expect(splitMessage("A - B - C")).toEqual(["A", "B - C"]);
  });

  it("keeps a message without dash on one line", () => {
    expect(splitMessage("SAFETY CAR THROUGH THE PIT LANE")).toEqual(["SAFETY CAR THROUGH THE PIT LANE"]);
  });

  it("does not break on a dash inside a word or time", () => {
    expect(splitMessage("PIT-LANE CLOSED")).toEqual(["PIT-LANE CLOSED"]);
    expect(splitMessage("TURN 1-2 INCIDENT")).toEqual(["TURN 1-2 INCIDENT"]);
  });

  it("handles prefix case, extra spaces and odd input", () => {
    expect(splitMessage("  fia stewards:   X - Y  ")).toEqual(["X", "Y"]);
    expect(splitMessage("")).toEqual([""]);
    expect(splitMessage("FIA STEWARDS: ONLY ONE PART - ")).toEqual(["ONLY ONE PART -"]);
    expect(splitMessage("FIA STEWARDS: - ONLY SECOND")).toEqual(["- ONLY SECOND"]);
  });
});

describe("segments", () => {
  const col = [{ number: "43", tla: "COL", colour: "#2293D1" }];

  it("colours the driver and the kind of information", () => {
    expect(segments("TURN 14 INCIDENT INVOLVING CAR 43 (COL) UNDER INVESTIGATION", col)).toEqual([
      { text: "TURN 14 " },
      { text: "INCIDENT", colour: undefined, tone: "orange" },
      { text: " INVOLVING CAR " },
      { text: "43 (COL)", colour: "#2293D1", tone: undefined },
      { text: " UNDER INVESTIGATION" },
    ]);
  });

  it("colours DELETED red", () => {
    const parts = segments("CAR 41 (LIN) TIME 1:31.500 DELETED", []);
    expect(parts.map((p) => p.text).join("")).toBe("CAR 41 (LIN) TIME 1:31.500 DELETED");
    expect(parts.find((p) => p.tone === "red")?.text).toBe("DELETED");
  });

  it("covers every keyword", () => {
    const tones = (text: string) => segments(text, []).filter((s) => s.tone).map((s) => `${s.text}:${s.tone}`);
    expect(tones("5 SECOND PENALTY")).toEqual(["PENALTY:red"]);
    expect(tones("WARNING FOR CAR")).toEqual(["WARNING:orange"]);
    expect(tones("PIT EXIT OPEN")).toEqual(["OPEN:green"]);
    expect(tones("PIT EXIT CLOSED")).toEqual(["CLOSED:red"]);
    expect(tones("DRS ENABLED")).toEqual(["ENABLED:green"]);
    expect(tones("DRS DISABLED")).toEqual(["DISABLED:red"]);
  });

  it("shows a served penalty in green, without a red penalty", () => {
    const tones = (line: string) => segments(line, [], true).filter((s) => s.tone).map((s) => `${s.text}:${s.tone}`);
    expect(tones("PENALTY SERVED")).toEqual(["PENALTY SERVED:green"]);
    expect(tones("5 SECOND TIME PENALTY FOR CAR 23 (ALB) (14:40:00)")).toEqual([]);
  });

  it("only matches whole words and only the first occurrence", () => {
    expect(segments("REOPENED", []).filter((s) => s.tone)).toEqual([]);
    expect(segments("PENALTY AND PENALTY", []).filter((s) => s.tone)).toHaveLength(1);
  });

  it("colours every mention of a driver", () => {
    const parts = segments("43 (COL) PASSED 43 (COL)", col);
    expect(parts.filter((p) => p.colour)).toHaveLength(2);
  });

  it("always gives back the original text", () => {
    for (const line of ["", "PLAIN TEXT", "INCIDENT 43 (COL) DELETED OPEN"]) {
      expect(segments(line, col).map((s) => s.text).join("")).toBe(line);
    }
  });

  it("does not colour a keyword inside a driver mention", () => {
    const parts = segments("CAR 1 (OPEN)", [{ number: "1", tla: "OPEN", colour: "#FF0000" }]);
    expect(parts.filter((p) => p.tone)).toEqual([]);
    expect(parts.filter((p) => p.colour)).toHaveLength(1);
  });
});

describe("readableColour", () => {
  it("keeps bright colours", () => {
    expect(readableColour("#27F4D2")).toBe("#27f4d2");
    expect(readableColour("FFFFFF")).toBe("#ffffff");
  });

  it("lightens dark colours", () => {
    const light = readableColour("#000000");
    expect(light).not.toBe("#000000");
    const n = parseInt(light.slice(1), 16);
    expect(((n >> 16) & 255) / 255).toBeGreaterThan(0.5);
    expect(readableColour("#1B3D8F")).not.toBe("#1b3d8f");
  });

  it("gives white for invalid input", () => {
    expect(readableColour("")).toBe("#ffffff");
    expect(readableColour("nope")).toBe("#ffffff");
    expect(readableColour("#12")).toBe("#ffffff");
  });
});
