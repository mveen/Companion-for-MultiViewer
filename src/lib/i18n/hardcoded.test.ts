// Texts belong in the locale files. This reads every Svelte page and names each word
// that is written straight into it, so that no language stays half translated.
// @ts-expect-error type error without @types/node package
import { readdirSync, readFileSync } from "node:fs";
import { parse } from "svelte/compiler";
import { describe, expect, it } from "vitest";

/** Names, the same in every language: a licence, and the sources of the radar and its map. */
const NAMES = /\b(MIT|RainViewer|LibreWXR|Open-Meteo|OpenStreetMap|OpenFreeMap)\b/g;
/** Attributes that people see or hear. */
const SPOKEN = ["title", "aria-label", "aria-description", "aria-valuetext", "placeholder", "alt"];

const src = new URL("../../", import.meta.url);
const pages = (readdirSync(src, { recursive: true }) as string[]).filter((f) => f.endsWith(".svelte")).sort();

type Node = { type?: string; name?: string; data?: string; value?: unknown; [key: string]: unknown };

/** Three letters or more in a row: shorter ones are units and symbols (s, km). */
const isText = (text: string) => /\p{L}{3,}/u.test(text.replace(NAMES, ""));

function hardcoded(source: string): string[] {
  const found: string[] = [];
  /** `spoken`: inside something people see, where a plain string counts as text too. */
  const visit = (node: unknown, spoken: boolean) => {
    if (Array.isArray(node)) return node.forEach((n) => visit(n, spoken));
    if (typeof node !== "object" || node === null) return;
    const n = node as Node;
    if (n.type === "Comment" || n.type === "StyleSheet") return;
    if (n.type === "Attribute") {
      if (SPOKEN.includes(n.name!)) visit(n.value, true);
      return;
    }
    if (n.type === "Text") {
      if (isText(n.data!)) found.push(n.data!.trim());
      return;
    }
    // {condition ? "Some text" : other}: the outcomes count, the condition does not.
    if (n.type === "ExpressionTag") return visit(n.expression, true);
    if (n.type === "ConditionalExpression") return visit([n.consequent, n.alternate], spoken);
    if (n.type === "LogicalExpression") return visit([n.left, n.right], spoken);
    if (n.type === "TemplateLiteral") {
      for (const q of n.quasis as { value: { cooked: string } }[]) if (spoken && isText(q.value.cooked)) found.push(q.value.cooked.trim());
      return;
    }
    if (n.type === "Literal") {
      if (spoken && typeof n.value === "string" && isText(n.value)) found.push(n.value);
      return;
    }
    // Calls and other code: their strings are keys and names, not texts.
    if (/Expression$|^Identifier$/.test(n.type ?? "")) return;
    for (const child of Object.values(n)) visit(child, false);
  };
  visit(parse(source, { modern: true }).fragment, false);
  return found;
}

describe("texts written straight into a page", () => {
  it("are recognised", () => {
    expect(hardcoded("<p>Hello</p>")).toEqual(["Hello"]);
    expect(hardcoded('<b title="Close it">×</b>')).toEqual(["Close it"]);
    expect(hardcoded('<b aria-label={open ? "Close" : t("x.open")}>{n} km</b>')).toEqual(["Close"]);
    expect(hardcoded('{#if a}{b ?? "nothing"}{/if}')).toEqual(["nothing"]);
    expect(hardcoded("<p>{`${n} laps`}</p>")).toEqual(["laps"]);
    expect(hardcoded('<p class="big one">{t("a.key")} · {kind === "race" ? 1 : 2}</p>')).toEqual([]);
  });

  it.each(pages)("%s has none", (page) => {
    expect(hardcoded(readFileSync(new URL(page, src), "utf8"))).toEqual([]);
  });
});
