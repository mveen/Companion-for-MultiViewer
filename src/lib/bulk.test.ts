import { describe, expect, it, vi } from "vitest";
import { bulkTargets, runBulk } from "./bulk";
import { PLACEABLE } from "./placing";

const none = { visible: {}, placing: [] };
const all = {
  visible: Object.fromEntries(PLACEABLE.map((label) => [label, true])),
  placing: [...PLACEABLE],
};
const mixed = { visible: { racecontrol: true, sectors: true }, placing: ["sectors"] };

describe("bulkTargets", () => {
  it("opens only what is closed", () => {
    expect(bulkTargets("open", none)).toEqual(["racecontrol", "sectors", "crash", "radar", "moments", "missed", "battles", "quali", "potential", "pits", "tyres", "longruns", "crossover", "director", "driver1", "driver2", "driver3", "driver4"]);
    expect(bulkTargets("open", mixed)).toEqual(["crash", "radar", "moments", "missed", "battles", "quali", "potential", "pits", "tyres", "longruns", "crossover", "director", "driver1", "driver2", "driver3", "driver4"]);
    expect(bulkTargets("open", mixed, ["driver1", "driver2", "driver3", "driver4"])).toEqual(["crash", "radar", "moments", "missed", "battles", "quali", "potential", "pits", "tyres", "longruns", "crossover", "director"]);
    expect(bulkTargets("open", all)).toEqual([]);
  });

  it("locks only what is being placed", () => {
    expect(bulkTargets("lock", mixed)).toEqual(["sectors"]);
    expect(bulkTargets("lock", none)).toEqual([]);
  });

  it("arranges only open windows that are not yet being placed", () => {
    expect(bulkTargets("arrange", mixed)).toEqual(["racecontrol"]);
    expect(bulkTargets("arrange", none)).toEqual([]);
    expect(bulkTargets("arrange", all)).toEqual([]);
  });

  it("closes only what is open", () => {
    expect(bulkTargets("close", mixed)).toEqual(["racecontrol", "sectors"]);
    expect(bulkTargets("close", none)).toEqual([]);
  });

  it("ignores unknown labels, such as the configuration window", () => {
    expect(bulkTargets("lock", { visible: { config: true }, placing: ["config"] })).toEqual([]);
    expect(bulkTargets("close", { visible: { config: true }, placing: [] })).toEqual([]);
  });
});

describe("runBulk", () => {
  it("uses the same commands as the buttons per window", async () => {
    const invoke = vi.fn(async () => {});
    await runBulk("open", mixed, invoke, PLACEABLE.slice(4));
    expect(invoke.mock.calls).toEqual([
      ["set_overlay_visible", { label: "crash", visible: true }],
      ["set_overlay_visible", { label: "radar", visible: true }],
    ]);
    invoke.mockClear();
    await runBulk("lock", mixed, invoke);
    expect(invoke.mock.calls).toEqual([["set_placing", { label: "sectors", placing: false }]]);
    invoke.mockClear();
    await runBulk("arrange", mixed, invoke);
    expect(invoke.mock.calls).toEqual([["set_placing", { label: "racecontrol", placing: true }]]);
    invoke.mockClear();
    await runBulk("close", mixed, invoke);
    expect(invoke.mock.calls).toEqual([
      ["set_overlay_visible", { label: "racecontrol", visible: false }],
      ["set_overlay_visible", { label: "sectors", visible: false }],
    ]);
  });

  it("carries on after a failing window and reports it", async () => {
    const invoke = vi.fn(async (_command: string, args: Record<string, unknown>) => {
      if (args.label === "racecontrol") throw "window not found";
    });
    expect(await runBulk("open", none, invoke)).toEqual(["racecontrol: window not found"]);
    expect(invoke).toHaveBeenCalledTimes(PLACEABLE.length);
  });
});
