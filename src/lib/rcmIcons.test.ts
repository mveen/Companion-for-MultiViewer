// @ts-expect-error type error without @types/node package
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import rustSource from "../../src-tauri/src/model/kinds.rs?raw";
import { ICON_FOR, ICON_SVG, MESSAGE_KINDS, TONE_COLOUR } from "./rcmIcons";

const theme: string = readFileSync(new URL("./theme.css", import.meta.url), "utf8");

describe("message icons", () => {
  it("has an icon for every kind, and every icon is drawn", () => {
    for (const kind of MESSAGE_KINDS) {
      const entry = ICON_FOR[kind];
      expect(entry, kind).toBeDefined();
      expect(ICON_SVG[entry.icon], `${kind} -> ${entry.icon}`).toBeTruthy();
      const name = /^var\((--[\w-]+)\)$/.exec(TONE_COLOUR[entry.tone])?.[1];
      expect(theme).toMatch(new RegExp(`${name}: #[0-9a-f]{6};`));
    }
  });

  it("draws every icon as valid-looking markup", () => {
    for (const [id, svg] of Object.entries(ICON_SVG)) {
      const opens = (svg.match(/<(?!\/)[a-z]+/g) ?? []).length;
      expect(opens, id).toBeGreaterThan(0);
      expect(svg, id).not.toContain("undefined");
    }
  });

  it("uses the same kinds as the Rust core", () => {
    const body = /pub enum MessageKind \{([\s\S]*?)\n\}/.exec(rustSource)?.[1] ?? "";
    const rust = body
      .split(",")
      .map((v) => v.trim())
      .filter(Boolean)
      .map((v) => v[0].toLowerCase() + v.slice(1));
    expect([...rust].sort()).toEqual([...MESSAGE_KINDS].sort());
  });
});

describe("cut-outs in icons", () => {
  it("follow the tile colour", () => {
    for (const icon of ["incident", "stopGo", "clockX", "clockPlus", "clockCheck"] as const) {
      expect(ICON_SVG[icon]).toContain("var(--knockout");
    }
    // var() is ignored in an SVG presentation attribute, so it has to be in a style.
    for (const svg of Object.values(ICON_SVG)) expect(svg).not.toMatch(/(fill|stroke)="var\(/);
  });
});
