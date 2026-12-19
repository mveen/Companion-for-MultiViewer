import { describe, expect, it } from "vitest";
import { lossText, rateText, rowFor, sparkPath, type TyreBoard } from "./tyres";

describe("tyre wear helpers", () => {
  it("writes the loss per lap with two decimals and a sign", () => {
    expect(lossText(0.04)).toBe("+0.04 s");
    expect(lossText(0.114)).toBe("+0.11 s");
    expect(lossText(-0.02)).toBe("−0.02 s");
    expect(lossText(0.001)).toBe("+0.00 s");
    expect(lossText(-0.001)).toBe("+0.00 s");
  });

  it("writes a rate with one decimal and never below zero", () => {
    expect(rateText(0.62)).toBe("+0.6");
    expect(rateText(-0.3)).toBe("+0.0");
  });

  it("draws a flat stint flat and puts the slowest lap at the top", () => {
    const flat = sparkPath(
      [0, 1, 2].map((i) => ({ lap: 10 + i, delta: 0, traffic: false, cliff: false })),
      100,
      20,
    );
    expect(flat.dots.map((p) => p.y)).toEqual([17, 17, 17]);
    expect(flat.dots[0].x).toBe(3);
    expect(flat.dots[2].x).toBe(97);
    expect(flat.d.startsWith("M3.0 17.0L")).toBe(true);
    const cliff = sparkPath(
      [
        { lap: 1, delta: 0, traffic: false, cliff: false },
        { lap: 2, delta: 2, traffic: false, cliff: true },
      ],
      100,
      20,
    );
    expect(cliff.dots[1].y).toBe(3);
    expect(cliff.dots[1].cliff).toBe(true);
    expect(sparkPath([], 100, 20)).toEqual({ d: "", dots: [] });
  });

  it("finds a driver's row", () => {
    const board: TyreBoard = { lap: 3, totalLaps: 57, rule: true, fuelPerLap: 0.04, rows: [] };
    expect(rowFor(board, "16")).toBeNull();
    expect(rowFor(null, "16")).toBeNull();
  });
});
