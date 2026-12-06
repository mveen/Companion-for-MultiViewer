import { describe, expect, it } from "vitest";
import { buildRows, formatRemaining, layoutFor, sectorTone } from "./sectors";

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

describe("layoutFor", () => {
  it("uses two rows in a window of normal shape", () => {
    const l = layoutFor(22, 300, 130);
    expect(l.rows).toBe(2);
    expect(l.cols).toBe(11);
  });
  it("uses one row in a long, low window", () => {
    const l = layoutFor(22, 900, 70);
    expect(l.rows).toBe(1);
    expect(l.cols).toBe(22);
  });
  it("fits the cells inside the window", () => {
    for (const [count, w, h] of [[12, 200, 100], [25, 300, 130], [22, 160, 60], [25, 1000, 62], [22, 270, 400]]) {
      const l = layoutFor(count, w, h);
      expect(l.cols * l.cell + (l.cols - 1) * 3 + 12).toBeLessThanOrEqual(w + 0.001);
      expect(l.head + 12 + l.rows * l.cell * 1.2 + (l.rows - 1) * 3).toBeLessThanOrEqual(h + 0.001);
    }
  });
  it("copes with no sectors", () => {
    expect(layoutFor(0, 300, 130).cols).toBeGreaterThanOrEqual(1);
  });
});
