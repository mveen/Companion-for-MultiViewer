// A new window has to be registered in the core, the app settings, its page, the texts
// the README and the user guide too. These tests compare each of them with the list in windows.ts.
// @ts-expect-error type error without @types/node package
import { existsSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { TILE_ICONS } from "./configIcons";
import { en } from "./i18n/locales/en";
import { groupOf, minSize, SESSION_KINDS, usefulIn, WINDOW_GROUPS, WINDOW_LABELS, WINDOW_NAMES, WINDOWS, type WindowName } from "./windows";

const root = new URL("../../", import.meta.url);
const read = (path: string): string => readFileSync(new URL(path, root), "utf8");
const sorted = (list: readonly string[]) => [...list].sort();
const nameOf = (label: string) => label.replace(/^driver\d$/, "driver") as WindowName;

type AppWindow = { label: string; url: string; minWidth: number; minHeight: number; create?: boolean };
const appWindows = (JSON.parse(read("src-tauri/tauri.conf.json")).app.windows as AppWindow[]).filter((w) => w.label !== "config");
const core = [...read("src-tauri/src/windows.rs").matchAll(/^ {4}\("(\w+)", ([\d.]+), ([\d.]+)\),$/gm)].map(
  ([, label, width, height]) => ({ label, min: { width: Number(width), height: Number(height) } }),
);

describe("window list", () => {
  it("lists every window once, in the order the user chose", () => {
    expect(new Set(WINDOW_NAMES).size).toBe(WINDOW_NAMES.length);
    expect(WINDOW_NAMES[0]).toBe("racecontrol");
    expect(WINDOW_NAMES.at(-1)).toBe("director");
    expect(WINDOW_LABELS).toHaveLength(WINDOWS.length + 3);
  });

  it("keeps the windows of a group together, in the order of the groups", () => {
    const places = WINDOW_NAMES.map((name) => WINDOW_GROUPS.indexOf(groupOf(name)));
    expect(places).toEqual([...places].sort((a, b) => a - b));
    expect(new Set(places).size).toBe(WINDOW_GROUPS.length);
  });

  it("marks at least one session for each window, in R / Q / P order", () => {
    for (const name of WINDOW_NAMES) {
      expect(usefulIn(name).length, name).toBeGreaterThan(0);
      expect(SESSION_KINDS.filter((k) => usefulIn(name).includes(k)), name).toEqual(usefulIn(name));
    }
  });
});

describe("the same windows everywhere", () => {
  it("the core (windows.rs)", () => {
    expect(sorted(core.map((w) => w.label))).toEqual(sorted(WINDOW_LABELS));
    for (const { label, min } of core) expect(min, label).toEqual(minSize(nameOf(label)));
  });

  it("the app settings (tauri.conf.json)", () => {
    expect(sorted(appWindows.map((w) => w.label))).toEqual(sorted(WINDOW_LABELS));
    for (const w of appWindows) {
      expect(w.url, w.label).toBe(`/${nameOf(w.label)}`);
      expect({ width: w.minWidth, height: w.minHeight }, w.label).toEqual(minSize(nameOf(w.label)));
    }
  });

  it("no window is loaded at startup, only when you open it", () => {
    expect(appWindows.filter((w) => w.create !== false).map((w) => w.label)).toEqual([]);
  });

  it("the permissions (capabilities/default.json)", () => {
    expect(sorted(JSON.parse(read("src-tauri/capabilities/default.json")).windows)).toEqual(sorted(WINDOW_LABELS));
  });

  it.each(WINDOW_NAMES)("%s has a page, an icon, a name and a line in the README and the user guide", (name) => {
    const page = `src/routes/${name}/+page.svelte`;
    expect(existsSync(new URL(page, root))).toBe(true);
    expect(read(page)).toContain(`minSize("${name}")`);
    expect(TILE_ICONS[name]).toMatch(/^M/);
    expect(en[`config.window.${name}.hint`]).toBeTruthy();
    for (const file of ["README.md", "docs/user-guide.md"]) {
      expect(read(file).toLowerCase(), file).toContain(`**${en[`config.window.${name}`].toLowerCase()}`);
    }
  });
});
