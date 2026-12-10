import { describe, expect, it, vi } from "vitest";
import { installWindowMenu, keepsOwnMenu } from "./windowMenu";

function setup(show = vi.fn(() => Promise.resolve())) {
  const host = new EventTarget();
  const stop = installWindowMenu(host as never, show);
  const click = () => {
    const event = new Event("contextmenu", { cancelable: true });
    host.dispatchEvent(event);
    return event;
  };
  return { show, stop, click };
}

describe("window menu", () => {
  it("replaces the web view menu", () => {
    const { show, click } = setup();
    expect(click().defaultPrevented).toBe(true);
    expect(show).toHaveBeenCalledTimes(1);
  });

  it("stops after cleanup", () => {
    const { show, stop, click } = setup();
    stop();
    expect(click().defaultPrevented).toBe(false);
    expect(show).not.toHaveBeenCalled();
  });

  it("survives a core that does not answer", async () => {
    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    const { click } = setup(vi.fn(() => Promise.reject(new Error("gone"))));
    click();
    await Promise.resolve();
    await Promise.resolve();
    expect(log).toHaveBeenCalled();
    log.mockRestore();
  });

  it("leaves the menu of text fields alone", () => {
    expect(keepsOwnMenu({ tagName: "INPUT", type: "number" })).toBe(true);
    expect(keepsOwnMenu({ tagName: "TEXTAREA" })).toBe(true);
    expect(keepsOwnMenu({ tagName: "INPUT", type: "checkbox" })).toBe(false);
    expect(keepsOwnMenu({ tagName: "MAIN" })).toBe(false);
    expect(keepsOwnMenu(null)).toBe(false);
  });
});

import { buildDriverMenu, pickedDriver } from "./windowMenu";

describe("switch driver menu", () => {
  const cars = [
    { number: "14", tla: "ALO", name: "Fernando Alonso", team: "Aston Martin" },
    { number: "10", tla: "GAS", name: "Pierre Gasly", team: "Alpine" },
    { number: "43", tla: "COL", name: "Franco Colapinto", team: "Alpine" },
    { number: "18", tla: "STR", name: "Lance Stroll", team: "Aston Martin" },
    { number: "x", tla: "BAD", name: "Bad", team: "Alpine" },
  ];

  it("groups by team, teams and drivers in alphabetical order", () => {
    const menu = buildDriverMenu(cars, "18", "Switch driver")!;
    expect(menu.title).toBe("Switch driver");
    expect(menu.current).toBe("18");
    expect(menu.groups.map((g) => g.team)).toEqual(["Alpine", "Aston Martin"]);
    expect(menu.groups[0].cars).toEqual([
      { number: "43", text: "COL: Franco Colapinto" },
      { number: "10", text: "GAS: Pierre Gasly" },
    ]);
  });

  it("has no menu without cars", () => {
    expect(buildDriverMenu([], "", "x")).toBeNull();
  });

  it("falls back when a name or abbreviation is missing", () => {
    const menu = buildDriverMenu([{ number: "7", tla: "", name: "", team: "" }], "", "x")!;
    expect(menu.groups).toEqual([{ team: "–", cars: [{ number: "7", text: "#7" }] }]);
  });

  it("only accepts a pick for this window", () => {
    expect(pickedDriver({ label: "driver2", number: "44" }, "driver2")).toBe("44");
    expect(pickedDriver({ label: "driver1", number: "44" }, "driver2")).toBeNull();
    expect(pickedDriver({ label: "driver2", number: "4x" }, "driver2")).toBeNull();
    expect(pickedDriver(null, "driver2")).toBeNull();
  });
});
