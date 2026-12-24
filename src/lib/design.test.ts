// The agreements in docs/design-system.md that can be read from the code: text sizes, named
// colours, and what moves when macOS asks for less movement. What it looks like in the end is
// checked by the screen tests.
// @ts-expect-error type error without @types/node package
import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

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
