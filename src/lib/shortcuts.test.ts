// @ts-expect-error type error without @types/node package
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  DEFAULT_SHORTCUTS,
  SHORTCUT_ACTIONS,
  fromKeyPress,
  isUsable,
  normalizeShortcuts,
  shortcutLabel,
  usedBy,
} from "./shortcuts";
import { normalizeSettings } from "./settings";

const press = (code: string, mods: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}) => ({
  code,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

describe("shortcuts", () => {
  it("uses the same action names as the app", () => {
    const rust = readFileSync(new URL("../../src-tauri/src/shortcuts.rs", import.meta.url), "utf8");
    for (const action of SHORTCUT_ACTIONS) expect(rust).toContain(`=> "${action}"`);
    const count = [...rust.matchAll(/Action::\w+ => "\w+",/g)].length;
    expect(count).toBe(SHORTCUT_ACTIONS.length);
  });

  it("has usable, distinct defaults", () => {
    const seen = new Set<string>();
    for (const action of SHORTCUT_ACTIONS) {
      const keys = DEFAULT_SHORTCUTS[action];
      expect(isUsable(keys), action).toBe(true);
      expect(seen.has(keys)).toBe(false);
      seen.add(keys);
    }
  });

  it("shows keys the macOS way", () => {
    expect(shortcutLabel("Control+Alt+KeyR")).toBe("⌃⌥R");
    expect(shortcutLabel("Control+Alt+Space")).toBe("⌃⌥ Space");
    expect(shortcutLabel("Control+Alt+ArrowLeft")).toBe("⌃⌥←");
    expect(shortcutLabel("Super+Shift+Digit5")).toBe("⇧⌘5");
    expect(shortcutLabel("F5")).toBe("F5");
    expect(shortcutLabel("")).toBe("");
    expect(shortcutLabel("Control+Nonsense")).toBe("");
  });

  it("turns a key press into keys, in a fixed order", () => {
    expect(fromKeyPress(press("KeyR", { altKey: true, ctrlKey: true }))).toBe("Control+Alt+KeyR");
    expect(fromKeyPress(press("ArrowLeft", { metaKey: true, shiftKey: true }))).toBe("Shift+Super+ArrowLeft");
    // Only a modifier held so far: not yet a shortcut.
    expect(fromKeyPress(press("ControlLeft", { ctrlKey: true }))).toBeNull();
    expect(fromKeyPress(press("AltRight", { altKey: true }))).toBeNull();
  });

  it("needs Control, Option or Command, except for F-keys", () => {
    expect(isUsable("KeyA")).toBe(false);
    expect(isUsable("Shift+KeyA")).toBe(false);
    expect(isUsable("Alt+KeyA")).toBe(true);
    expect(isUsable("Super+KeyA")).toBe(true);
    expect(isUsable("F9")).toBe(true);
    expect(isUsable("Control+Control+KeyA")).toBe(false);
  });

  it("repairs broken settings but keeps a shortcut that is off", () => {
    const keys = normalizeShortcuts({ pauseAll: "", back: "Shift+KeyA", forward: 12, return: "Alt+KeyZ", junk: "Alt+KeyQ" });
    expect(keys.pauseAll).toBe("");
    expect(keys.back).toBe(DEFAULT_SHORTCUTS.back);
    expect(keys.forward).toBe(DEFAULT_SHORTCUTS.forward);
    expect(keys.return).toBe("Alt+KeyZ");
    expect(Object.keys(keys).sort()).toEqual([...SHORTCUT_ACTIONS].sort());
    expect(normalizeShortcuts(null)).toEqual(DEFAULT_SHORTCUTS);
  });

  it("finds another action with the same keys", () => {
    expect(usedBy(DEFAULT_SHORTCUTS, "Control+Alt+KeyR", "pauseAll")).toBe("skipRedFlag");
    expect(usedBy(DEFAULT_SHORTCUTS, "Alt+Control+KeyR", "pauseAll")).toBe("skipRedFlag");
    expect(usedBy(DEFAULT_SHORTCUTS, "Control+Alt+KeyR", "skipRedFlag")).toBeNull();
    expect(usedBy(DEFAULT_SHORTCUTS, "Control+Alt+KeyZ", "pauseAll")).toBeNull();
  });

  it("keeps the lead-in within limits", () => {
    expect(normalizeSettings({ skipLeadIn: 500 }).skipLeadIn).toBe(120);
    expect(normalizeSettings({ skipLeadIn: -3 }).skipLeadIn).toBe(0);
    expect(normalizeSettings({}).skipLeadIn).toBe(30);
  });
});
