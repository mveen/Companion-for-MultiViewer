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
