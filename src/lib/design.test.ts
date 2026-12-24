// The agreements in docs/design-system.md that can be read from the code: text sizes, named
// colours, and what moves when macOS asks for less movement. What it looks like in the end is
// checked by the screen tests.
// @ts-expect-error type error without @types/node package
import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { readableColour } from "./rcm";

const root = new URL("../", import.meta.url);
const FILES: [name: string, text: string][] = (readdirSync(root, { recursive: true }) as string[])
  .filter((name) => /\.(svelte|css)$/.test(name))
  .map((name) => [name, readFileSync(new URL(name, root), "utf8")]);
const css = (text: string) => (text.includes("<style>") ? text.split("<style>")[1] : text.includes("<script") ? "" : text);

/** The smallest text anywhere, in px. */
const SMALLEST = 11;
/** Sizes in em an overlay may use besides --size-small and --size-label: content, a name, a number that matters, on air, the position. */
const SCALE = [1, 1.15, 1.3, 1.6, 2];
/** The driver in a race control message: the display font looks larger than the text around it. */
const EXCEPTIONS = ["routes/racecontrol/+page.svelte: 0.92em"];

describe("text sizes", () => {
  const sizes = FILES.flatMap(([name, text]) => [...css(text).matchAll(/font-size:\s*([^;]+);/g)].map((m) => [name, m[1]] as const));

  it("are never set under 11 px", () => {
    const fonts = FILES.flatMap(([name, text]) => [...css(text).matchAll(/\bfont:\s*([^;]+);/g)].map((m) => [name, m[1]] as const));
    const small = [...sizes, ...fonts].filter(([, value]) => {
      const px = /(?:^|\s)([\d.]+)px/.exec(value);
      return px && Number(px[1]) < SMALLEST;
    });
    expect(small).toEqual([]);
  });

  it("in em are on the scale of the design system", () => {
    const loose = sizes.filter(([, value]) => /^[\d.]+em$/.test(value) && !SCALE.includes(parseFloat(value))).map(([name, value]) => `${name}: ${value}`);
    expect(loose).toEqual(EXCEPTIONS);
  });
});

describe("colours", () => {
  it("used in more than one place have a name", () => {
    const count = new Map<string, number>();
    for (const [name, text] of FILES) {
      if (name.endsWith("theme.css") || name.endsWith("config.css")) continue;
      for (const [colour] of css(text).matchAll(/#[0-9a-f]{3,8}\b|rgba?\([^)]*\)/gi)) count.set(colour.toLowerCase(), (count.get(colour.toLowerCase()) ?? 0) + 1);
    }
    expect([...count].filter(([, n]) => n > 1)).toEqual([]);
  });

  it("have the name they are called by", () => {
    const known = new Set(FILES.flatMap(([, text]) => [...text.matchAll(/(--[\w-]+)["']?\s*:|style:(--[\w-]+)/g)].map((m) => m[1] ?? m[2])));
    // Set by a component on its own elements (style="--team: …" and style:--x).
    const used = FILES.flatMap(([name, text]) => [...text.matchAll(/var\((--[\w-]+)/g)].map((m) => `${name}: ${m[1]}`));
    expect(used.filter((u) => !known.has(u.split(": ")[1]))).toEqual([]);
  });
});

describe("contrast (WCAG 2.2 AA: 4.5:1)", () => {
  const theme = FILES.find(([name]) => name.endsWith("theme.css"))![1];
  type Rgb = number[];
  const hex = (colour: string): Rgb => [1, 3, 5].map((i) => parseInt(colour.slice(i, i + 2), 16));
  const named = (name: string) => hex(new RegExp(`--${name}: (#[0-9a-f]{6});`).exec(theme)![1]);
  const light = (colour: Rgb) => {
    const [r, g, b] = colour.map((c) => (c / 255 <= 0.03928 ? c / 255 / 12.92 : ((c / 255 + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05;
  };
  const contrast = (a: Rgb, b: Rgb) => Math.max(light(a), light(b)) / Math.min(light(a), light(b));
  /** Colours of the teams, 2024 to 2026: MultiViewer sends them, `readableColour` lightens the dark ones. */
  const teams = ["FF8000", "E8002D", "F91536", "3671C6", "4781D7", "27F4D2", "229971", "358C75", "2293D1", "00A1E8", "64C4FF", "1868DB", "6692FF", "6C98FF", "52E252", "F50537", "B6BABD", "9C9FA2", "909090"];
  const words = ["text", "text-soft", "text-muted", "red-text", "flag-yellow", "flag-green"];

  it("holds for a race control message, whatever picture is behind it", () => {
    const [r, g, b, share] = /--message-bg: rgba\((.+)\);/.exec(theme)![1].split(",").map(Number);
    for (const picture of [255, 0]) {
      const behind = [r, g, b].map((c) => c * share + picture * (1 - share));
      const low = [...words.map((n) => [n, named(n)] as const), ...teams.map((t) => [t, hex(readableColour(t))] as const)].filter(([, c]) => contrast(c, behind) < 4.5);
      expect(low.map(([name]) => name), `picture ${picture}`).toEqual([]);
    }
  });

  it("holds for grey text on a panel, and no row of Potential makes it see-through", () => {
    expect(contrast(named("text-muted"), named("panel"))).toBeGreaterThan(4.5);
    expect(contrast(named("text-muted"), named("panel-raised"))).toBeGreaterThan(4.5);
    expect(css(FILES.find(([name]) => name.endsWith("potential/+page.svelte"))![1])).not.toContain("opacity");
  });
});

describe("less movement", () => {
  it("every animation says what it does with Reduce motion on", () => {
    const missing = FILES.filter(([, text]) => /@keyframes/.test(text) && !/prefers-reduced-motion/.test(text)).map(([name]) => name);
    expect(missing).toEqual([]);
  });

  it("nothing scrolls smoothly without asking", () => {
    const wrong = FILES.filter(([, text]) => /behavior: "smooth"|scroll-behavior: smooth/.test(text)).map(([name]) => name);
    expect(wrong).toEqual([]);
  });
});
