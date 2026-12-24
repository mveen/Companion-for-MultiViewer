import { describe, expect, it, vi } from "vitest";

// A fixed table, so the test does not depend on the generated numbers.
vi.mock("./pitLossHistory", () => ({
  PIT_LOSS_BY_CIRCUIT: {
    39: { seconds: 25.4, stops: 88, from: 2022, to: 2026 },
    10: { seconds: 21.1, stops: 43, from: 2022, to: 2026 },
    7: { seconds: 18.5, stops: 84, from: 2022, to: 2026 },
    153: { seconds: 26.7, stops: 11, from: 2026, to: 2026 },
    12: { seconds: 27, stops: 19, from: 2026, to: 2026 },
  },
}));
vi.mock("./vscGain", () => ({
  VSC_GAIN_BY_CIRCUIT: {
    10: { gain: 7.4, stops: 8 },
    7: { gain: 6, stops: 2 },
    12: { gain: 4.6, stops: 6 },
  },
}));
vi.mock("./radar/circuits", () => ({
  CIRCUITS: [
    { key: 10, name: "Melbourne" },
    { key: 46, name: "Suzuka" },
    { key: 39, name: "Monza" },
    { key: 7, name: "Spa-Francorchamps" },
    { key: 153, name: "Madrid" },
  ],
}));

const { pitLossRows, unknownCircuit, withOwn, withoutOwn, circuitName } = await import("./pitLossTable");
const { stopCost } = await import("./safetyCar");

const base = { pitLoss: 21, pitLossOwn: {}, scLossShare: 55, vscLossShare: 70 };
const row = (rows: ReturnType<typeof pitLossRows>, key: number) => rows.find((r) => r.key === key)!;

describe("pitLossRows", () => {
  it("lists the circuit list first, then other circuits with data, then circuits with only own values", () => {
    const rows = pitLossRows({ ...base, pitLossOwn: { "999": { normal: 23, vsc: null } } });
    expect(rows.map((r) => r.key)).toEqual([10, 46, 39, 7, 153, 12, 999]);
    expect(rows.map((r) => r.name)).toEqual(["Melbourne", "Suzuka", "Monza", "Spa-Francorchamps", "Madrid", "Sepang", "#999"]);
  });

  it("says where the normal value comes from", () => {
    const rows = pitLossRows(base);
    expect(row(rows, 39)).toMatchObject({ normal: 25.4, normalSource: "data", history: { stops: 88 }, own: false });
    expect(row(rows, 153)).toMatchObject({ normal: 26.7, normalSource: "few" });
    // On the circuit list but no history: the setting.
    expect(row(rows, 46)).toMatchObject({ normal: 21, normalSource: "default", history: null });
  });

  it("says where the VSC value comes from", () => {
    const rows = pitLossRows(base);
    expect(row(rows, 10)).toMatchObject({ vsc: 13.7, vscSource: "data", vscStops: 8 });
    // Too few VSC stops at Spa: the share.
    expect(row(rows, 7)).toMatchObject({ vsc: 12.95, vscSource: "share" });
    expect(row(rows, 46)).toMatchObject({ vsc: 14.7, vscSource: "share" });
  });

  it("puts the user's own values first and keeps the history to compare", () => {
    const rows = pitLossRows({ ...base, pitLossOwn: { "39": { normal: 24, vsc: null }, "10": { normal: null, vsc: 12 } } });
    expect(row(rows, 39)).toMatchObject({ normal: 24, normalSource: "own", history: { seconds: 25.4 }, vscSource: "share", own: true });
    expect(row(rows, 10)).toMatchObject({ normal: 21.1, normalSource: "data", vsc: 12, vscSource: "own", own: true });
  });

  it("shows exactly what the windows use before stops are measured", () => {
    const settings = { ...base, pitLossOwn: { "10": { normal: 22, vsc: null } } };
    for (const r of pitLossRows(settings)) {
      expect(r.normal).toBe(stopCost(null, settings, r.key, null).now);
      expect(r.vsc).toBe(stopCost(null, settings, r.key, "virtualSafetyCar").now);
    }
  });
});

describe("unknownCircuit", () => {
  it("is the setting and its VSC share", () => {
    expect(unknownCircuit({ ...base, pitLoss: 22 })).toEqual({ normal: 22, vsc: 15.4 });
  });
});

describe("withOwn / withoutOwn", () => {
  it("sets one value and keeps the other", () => {
    const a = withOwn({}, 39, "normal", 24);
    expect(a).toEqual({ "39": { normal: 24, vsc: null } });
    expect(withOwn(a, 39, "vsc", 15)).toEqual({ "39": { normal: 24, vsc: 15 } });
  });

  it("removes the circuit when both are empty, and leaves the input alone", () => {
    const a = { "39": { normal: 24, vsc: null }, "7": { normal: 19, vsc: 12 } };
    expect(withOwn(a, 39, "normal", null)).toEqual({ "7": { normal: 19, vsc: 12 } });
    expect(withoutOwn(a, 7)).toEqual({ "39": { normal: 24, vsc: null } });
    expect(a).toEqual({ "39": { normal: 24, vsc: null }, "7": { normal: 19, vsc: 12 } });
  });
});

describe("circuitName", () => {
  it("falls back to the key", () => {
    expect(circuitName(12)).toBe("Sepang");
    expect(circuitName(5)).toBe("#5");
  });
});
