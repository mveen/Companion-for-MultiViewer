import { expect, it } from "vitest";
import { parseNumber } from "./numberText";

it("reads a point and a comma alike", () => {
  expect(parseNumber("1.5")).toBe(1.5);
  expect(parseNumber(" 1,5 ")).toBe(1.5);
  expect(parseNumber("20")).toBe(20);
  expect(parseNumber("-3")).toBe(-3);
});

it("tells empty and nonsense apart", () => {
  expect(parseNumber("  ")).toBe("");
  for (const text of ["abc", "1.2.3", "1,000,000", "1e3", "Infinity", "."]) expect(parseNumber(text), text).toBeNaN();
});
