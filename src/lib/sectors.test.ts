import { describe, expect, it } from "vitest";
import { buildRows, sectorTone } from "./sectors";

describe("buildRows", () => {
  it("makes the minimum number of clear rows without data", () => {
    const rows = buildRows(null, 19);
    expect(rows).toHaveLength(19);
    expect(rows[0]).toEqual({ sector: 1, flag: "clear" });
    expect(rows[18]).toEqual({ sector: 19, flag: "clear" });
  });

  it("marks flagged sectors", () => {
    const rows = buildRows(
      { highest: 14, flagged: [{ sector: 7, flag: "doubleYellow" }, { sector: 14, flag: "yellow" }] },
      19,
    );
    expect(rows).toHaveLength(19);
    expect(rows[6]).toEqual({ sector: 7, flag: "doubleYellow" });
    expect(rows[13]).toEqual({ sector: 14, flag: "yellow" });
    expect(rows.filter((r) => r.flag !== "clear")).toHaveLength(2);
  });

  it("grows when a higher sector is reported", () => {
    const rows = buildRows({ highest: 23, flagged: [{ sector: 23, flag: "yellow" }] }, 19);
    expect(rows).toHaveLength(23);
    expect(rows[22]).toEqual({ sector: 23, flag: "yellow" });
  });

  it("grows for a cleared high sector too (highest stays)", () => {
    expect(buildRows({ highest: 21, flagged: [] }, 19)).toHaveLength(21);
  });

  it("never returns zero rows, even with bad input", () => {
    expect(buildRows(null, 0)).toHaveLength(1);
    expect(buildRows(null, NaN)).toHaveLength(1);
    expect(buildRows({ highest: 0, flagged: [] }, -3)).toHaveLength(1);
  });
});

describe("sectorTone", () => {
  it("maps flags to colours", () => {
    expect(sectorTone("clear")).toBe("green");
    expect(sectorTone("yellow")).toBe("yellow");
    expect(sectorTone("doubleYellow")).toBe("yellow");
  });
});
