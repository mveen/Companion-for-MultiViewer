// @ts-expect-error Node type definitions are not installed
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { stopCost } from "./safetyCar";
import { gainsFrom, VSC_GAIN_BY_CIRCUIT } from "./vscGain";

const files = import.meta.glob<{ licence: string; source: string; circuits: Record<string, { gain: number; stops: number }> }>("./openf1/*.json", { eager: true, import: "default" });

describe("the values from OpenF1", () => {
  it("are used where enough stops were measured, and are what the file says", () => {
    // Passes without the folder as well: a fork may delete it.
    for (const { circuits } of Object.values(files)) {
      expect(Object.keys(VSC_GAIN_BY_CIRCUIT)).toEqual(Object.keys(circuits));
      for (const [key, { gain, stops }] of Object.entries(circuits)) expect(VSC_GAIN_BY_CIRCUIT[Number(key)]).toEqual({ gain, stops });
    }
  });

  it("can be missing: then a stop costs the share from the settings", () => {
    expect(gainsFrom({})).toEqual({});
    const settings = { pitLoss: 20, pitLossOwn: {}, scLossShare: 55, vscLossShare: 70 };
    expect(stopCost(null, settings, 999, "virtualSafetyCar")).toMatchObject({ now: 14, nowSource: "share" });
  });

  it("say which licence they have, and are nowhere in the MIT code", () => {
    for (const file of Object.values(files)) {
      expect(file.source).toContain("OpenF1");
      expect(file.licence).toContain("CC BY-NC-SA 4.0");
    }
    expect(readFileSync(new URL("./pitLossHistory.ts", import.meta.url), "utf8")).not.toMatch(/vsc|openf1/i);
  });
});
