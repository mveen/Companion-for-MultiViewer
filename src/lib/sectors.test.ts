import { describe, expect, it } from "vitest";
import { buildRows, columnsFor, formatRemaining, sectorTone } from "./sectors";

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

describe("formatRemaining", () => {
  it("shows hours only when there are any", () => {
    expect(formatRemaining(6650)).toBe("1:50:50");
    expect(formatRemaining(3600)).toBe("1:00:00");
    expect(formatRemaining(725)).toBe("12:05");
    expect(formatRemaining(0)).toBe("0:00");
  });

  it("shows nothing when the time is unknown", () => {
    expect(formatRemaining(null)).toBe("");
    expect(formatRemaining(-1)).toBe("");
    expect(formatRemaining(Number.NaN)).toBe("");
  });
});

describe("slippery sectors", () => {
  it("are shown as their own state", () => {
    const rows = buildRows({ highest: 2, total: 3, flagged: [{ sector: 2, flag: "slippery" }] });
    expect(rows.map((r) => r.flag)).toEqual(["clear", "slippery", "clear"]);
    expect(sectorTone("slippery")).toBe("yellow");
  });
});

describe("columnsFor", () => {
  it("keeps two rows for small and large circuits", () => {
    expect(columnsFor(12)).toBe(6);
    expect(columnsFor(19)).toBe(10);
    expect(columnsFor(22)).toBe(11);
    expect(columnsFor(25)).toBe(13);
  });

  it("never gives zero columns", () => {
    expect(columnsFor(0)).toBe(1);
    expect(columnsFor(1)).toBe(1);
  });
});
