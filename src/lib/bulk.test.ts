import { describe, expect, it, vi } from "vitest";
import { bulkTargets, runBulk } from "./bulk";

const none = { visible: {}, placing: [] };
const all = {
  visible: { main: true, racecontrol: true, sectors: true, crash: true },
  placing: ["main", "racecontrol", "sectors", "crash"],
};
const mixed = { visible: { main: true, sectors: true }, placing: ["sectors"] };

describe("bulkTargets", () => {
  it("opens only what is closed", () => {
    expect(bulkTargets("open", none)).toEqual(["main", "racecontrol", "sectors", "crash"]);
    expect(bulkTargets("open", mixed)).toEqual(["racecontrol", "crash"]);
    expect(bulkTargets("open", all)).toEqual([]);
  });

  it("locks only what is being placed", () => {
    expect(bulkTargets("lock", mixed)).toEqual(["sectors"]);
    expect(bulkTargets("lock", none)).toEqual([]);
  });

  it("closes only what is open", () => {
    expect(bulkTargets("close", mixed)).toEqual(["main", "sectors"]);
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
    await runBulk("open", mixed, invoke);
    expect(invoke.mock.calls).toEqual([
      ["set_overlay_visible", { label: "racecontrol", visible: true }],
      ["set_overlay_visible", { label: "crash", visible: true }],
    ]);
    invoke.mockClear();
    await runBulk("lock", mixed, invoke);
    expect(invoke.mock.calls).toEqual([["set_placing", { label: "sectors", placing: false }]]);
    invoke.mockClear();
    await runBulk("close", mixed, invoke);
    expect(invoke.mock.calls).toEqual([
      ["set_overlay_visible", { label: "main", visible: false }],
      ["set_overlay_visible", { label: "sectors", visible: false }],
    ]);
  });

  it("carries on after a failing window and reports it", async () => {
    const invoke = vi.fn(async (_command: string, args: Record<string, unknown>) => {
      if (args.label === "main") throw "window not found";
    });
    expect(await runBulk("open", none, invoke)).toEqual(["main: window not found"]);
    expect(invoke).toHaveBeenCalledTimes(4);
  });
});
