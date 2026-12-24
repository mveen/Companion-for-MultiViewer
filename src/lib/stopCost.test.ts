import { describe, expect, it, vi } from "vitest";

// A fixed table, so the test does not depend on the generated numbers.
vi.mock("./pitLossHistory", () => ({
  PIT_LOSS_BY_CIRCUIT: {
    39: { seconds: 25, stops: 80, from: 2022, to: 2026 },
    7: { seconds: 18.5, stops: 80, from: 2022, to: 2026 },
    2: { seconds: 22, stops: 40, from: 2022, to: 2026 },
  },
}));
vi.mock("./vscGain", () => ({
  VSC_GAIN_BY_CIRCUIT: {
    39: { gain: 9, stops: 6 },
    7: { gain: 6, stops: 2 },
  },
}));

const { stopCost } = await import("./safetyCar");

const base = { pitLoss: 21, pitLossOwn: {}, scLossShare: 50, vscLossShare: 60 };

describe("stopCost", () => {
  it("is the normal loss when nothing is neutralised", () => {
    expect(stopCost(null, base, 39, null)).toMatchObject({ now: 25, nowSource: null, normal: { source: "circuit" } });
    expect(stopCost(null, base, null, null)).toMatchObject({ now: 21, normal: { source: "setting" } });
  });

  it("uses the VSC gain measured at the circuit when there are enough stops", () => {
    expect(stopCost(null, base, 39, "virtualSafetyCar")).toMatchObject({ now: 16, nowSource: "circuit", nowStops: 6 });
    // Too few stops at Spa: the share.
    expect(stopCost(null, base, 7, "virtualSafetyCar")).toMatchObject({ now: 11.1, nowSource: "share" });
    expect(stopCost(null, base, 2, "virtualSafetyCar")).toMatchObject({ now: 13.2, nowSource: "share" });
  });

  it("always uses the share under the Safety Car", () => {
    expect(stopCost(null, base, 39, "safetyCar")).toMatchObject({ now: 12.5, nowSource: "share" });
  });

  it("puts the user's own values above everything", () => {
    const own = { ...base, pitLossOwn: { "39": { normal: 24, vsc: 14.5 } } };
    expect(stopCost(null, own, 39, null)).toMatchObject({ now: 24, normal: { source: "own" } });
    expect(stopCost(null, own, 39, "virtualSafetyCar")).toMatchObject({ now: 14.5, nowSource: "own" });
    // Only a normal value: the circuit's VSC gain is taken from that.
    const onlyNormal = { ...base, pitLossOwn: { "39": { normal: 24, vsc: null } } };
    expect(stopCost(null, onlyNormal, 39, "virtualSafetyCar")).toMatchObject({ now: 15, nowSource: "circuit" });
    // Another circuit's values do not count.
    expect(stopCost(null, own, 2, null).normal.source).toBe("circuit");
  });
});
