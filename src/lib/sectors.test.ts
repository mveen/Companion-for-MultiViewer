import { describe, expect, it } from "vitest";
import { buildRows, sectorTone } from "./sectors";

describe("buildRows", () => {
  it("makes one clear row per sector of the circuit", () => {
    const rows = buildRows({ highest: 0, total: 19, flagged: [] });
    expect(rows).toHaveLength(19);
    expect(rows[0]).toEqual({ sector: 1, flag: "clear" });
    expect(rows[18]).toEqual({ sector: 19, flag: "clear" });
  });

  it("uses the circuit total, not the highest sector that happened to be mentioned", () => {
    expect(buildRows({ highest: 5, total: 21, flagged: [] })).toHaveLength(21);
  });

  it("marks flagged sectors", () => {
    const rows = buildRows({
      highest: 14,
      total: 19,
      flagged: [
        { sector: 7, flag: "doubleYellow" },
        { sector: 14, flag: "yellow" },
      ],
    });
    expect(rows).toHaveLength(19);
    expect(rows[6]).toEqual({ sector: 7, flag: "doubleYellow" });
    expect(rows[13]).toEqual({ sector: 14, flag: "yellow" });
    expect(rows.filter((r) => r.flag !== "clear")).toHaveLength(2);
  });

  it("shows only the sectors race control mentioned while the total is unknown", () => {
    const rows = buildRows({ highest: 14, total: null, flagged: [{ sector: 14, flag: "yellow" }] });
    expect(rows).toHaveLength(14);
    expect(rows[13]).toEqual({ sector: 14, flag: "yellow" });
  });

  it("still shows a flagged sector above the total (bad data must not hide a flag)", () => {
    const rows = buildRows({ highest: 23, total: 19, flagged: [{ sector: 23, flag: "yellow" }] });
    expect(rows).toHaveLength(23);
  });

  it("returns no rows, and does not guess a number, without any data", () => {
    expect(buildRows(null)).toEqual([]);
    expect(buildRows({ highest: 0, total: null, flagged: [] })).toEqual([]);
  });
});

describe("sectorTone", () => {
  it("maps flags to colours", () => {
    expect(sectorTone("clear")).toBe("green");
    expect(sectorTone("yellow")).toBe("yellow");
    expect(sectorTone("doubleYellow")).toBe("yellow");
  });
});
