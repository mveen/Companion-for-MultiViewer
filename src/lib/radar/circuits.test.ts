import { describe, expect, it } from "vitest";
import { chosenCircuit, circuitByKey, CIRCUITS } from "./circuits";

describe("circuits", () => {
  it("has unique keys and sensible positions", () => {
    expect(new Set(CIRCUITS.map((c) => c.key)).size).toBe(CIRCUITS.length);
    for (const c of CIRCUITS) {
      expect(Math.abs(c.lat)).toBeLessThan(70);
      expect(Math.abs(c.lon)).toBeLessThanOrEqual(180);
      expect(c.source).not.toBe("");
    }
  });

  it("covers the 24 races of 2027 plus replay extras", () => {
    expect(CIRCUITS).toHaveLength(27);
  });

  it("only mixes in radar where the estimate is all there is", () => {
    const mixed = CIRCUITS.filter((c) => c.realPast);
    expect(mixed.map((c) => c.name)).toEqual(["Melbourne", "Shanghai", "Istanbul", "Mexico City", "São Paulo"]);
    expect(mixed.every((c) => c.kind === "estimate")).toBe(true);
  });

  it("never claims detail without a named model", () => {
    for (const c of CIRCUITS) {
      expect(c.forecast.km === null).toBe(c.forecast.model === null);
    }
  });

  it("follows the session or the user's pick", () => {
    expect(chosenCircuit("auto", 55)?.name).toBe("Zandvoort");
    expect(chosenCircuit("auto", null)).toBeNull();
    expect(chosenCircuit("auto", 9999)).toBeNull();
    expect(chosenCircuit(10, 55)?.name).toBe("Melbourne");
    expect(circuitByKey(undefined)).toBeNull();
  });
});
