import { describe, expect, it } from "vitest";
import { exampleCrashes, normalizeCrashes, safeColor, splitName } from "./crash";

describe("safeColor", () => {
  it("accepts #RRGGBB in either case", () => {
    expect(safeColor("#3671C6")).toBe("#3671C6");
    expect(safeColor("#abcdef")).toBe("#abcdef");
  });

  it("turns everything else into grey", () => {
    for (const bad of ["", "3671C6", "#123", "#12345g", "red", "#3671C6; x: y", null, undefined, 5]) {
      expect(safeColor(bad), String(bad)).toBe("#808080");
    }
  });
});

describe("normalizeCrashes", () => {
  const good = { id: 2, number: "1", name: "Max VERSTAPPEN", tla: "VER", color: "#3671C6" };

  it("keeps valid alerts in order", () => {
    const other = { ...good, id: 3, number: "44", name: "Lewis HAMILTON", tla: "HAM" };
    expect(normalizeCrashes([good, other])).toEqual([good, other]);
  });

  it("returns an empty list for anything that is not a list", () => {
    for (const bad of [null, undefined, {}, "x", 5, true]) {
      expect(normalizeCrashes(bad)).toEqual([]);
    }
  });

  it("skips broken entries and does not throw", () => {
    const result = normalizeCrashes([
      null,
      "x",
      5,
      { id: "1", name: "A" },
      { id: 1 },
      { id: 1, name: "   " },
      { id: Number.NaN, name: "A" },
      good,
    ]);
    expect(result).toEqual([good]);
  });

  it("drops repeated ids and fills in missing optional fields", () => {
    const result = normalizeCrashes([{ id: 7, name: "A" }, { id: 7, name: "B" }]);
    expect(result).toEqual([{ id: 7, number: "", name: "A", tla: "", color: "#808080" }]);
  });

  it("replaces a dangerous colour", () => {
    expect(normalizeCrashes([{ ...good, color: "red; position: fixed" }])[0].color).toBe("#808080");
  });
});

describe("exampleCrashes", () => {
  it("gives one row with the given text and an id that never clashes with real alerts", () => {
    const [row, ...rest] = exampleCrashes("Example DRIVER");
    expect(rest).toEqual([]);
    expect(row.name).toBe("Example DRIVER");
    expect(row.id).toBeLessThan(0);
  });
});

describe("splitName", () => {
  it("separates first name and last name", () => {
    expect(splitName("Max VERSTAPPEN")).toEqual({ first: "Max", last: "VERSTAPPEN" });
    expect(splitName("Andrea Kimi ANTONELLI")).toEqual({ first: "Andrea Kimi", last: "ANTONELLI" });
  });

  it("keeps multi-word last names together", () => {
    expect(splitName("Nyck DE VRIES")).toEqual({ first: "Nyck", last: "DE VRIES" });
  });

  it("treats a name without a first name as all last name", () => {
    expect(splitName("RUS")).toEqual({ first: "", last: "RUS" });
    expect(splitName("Example DRIVER")).toEqual({ first: "Example", last: "DRIVER" });
    expect(splitName("  ")).toEqual({ first: "", last: "" });
  });
});
