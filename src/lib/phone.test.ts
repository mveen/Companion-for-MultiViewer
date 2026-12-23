// @ts-expect-error type error without @types/node package
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { en } from "./i18n/locales/en";
import { NO_AWAY, type AwayStatus } from "./missed";
import { isApplePhone } from "./phone/apple";
import { errorKey, keyFrom, Lines, parseDirector, parseSaved } from "./phone/link";
import { missedSoFar } from "./phone/moments";
import type { PitStop } from "./pits";
import type { Moment } from "./race";

const KEY = "0123456789abcdef".repeat(4);
const read = (path: string): string => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

describe("the phone's connection", () => {
  it("takes only a real key from the QR code", () => {
    expect(keyFrom(`#${KEY}`)).toBe(KEY);
    for (const bad of ["", "#", "#abc", `#${KEY}0`, "#<script>"]) expect(keyFrom(bad)).toBe("");
  });

  it("knows an iPhone and an iPad, also when an iPad says it is a Mac", () => {
    const apple = (userAgent: string, maxTouchPoints = 5) => isApplePhone({ userAgent, maxTouchPoints });
    expect(apple("Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X)")).toBe(true);
    expect(apple("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)")).toBe(true);
    expect(apple("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", 0)).toBe(false);
    expect(apple("Mozilla/5.0 (Linux; Android 16; Pixel 9)")).toBe(false);
  });

  it("survives damaged storage", () => {
    const empty = { key: "", driver: "", awake: true };
    for (const text of [null, "", "{", "null", "3", '{"key":5,"driver":"HAM"}']) expect(parseSaved(text)).toEqual(empty);
    expect(parseSaved(JSON.stringify({ key: KEY, driver: "44", awake: false }))).toEqual({ key: KEY, driver: "44", awake: false });
  });

  it("puts lines together that arrive in pieces", () => {
    const lines = new Lines();
    expect(lines.push('{"event":"lap","pay')).toEqual([]);
    expect(lines.push('load":1}\n\n{"event":"sync","payload":null}\n{"ev')).toEqual([
      { event: "lap", payload: 1 },
      { event: "sync", payload: null },
    ]);
    expect(lines.push("damaged\n")).toEqual([]);
    expect(lines.push('{"event":"a"}\n')).toEqual([{ event: "a", payload: undefined }]);
  });

  it("has a text for every error", () => {
    expect(errorKey("noRedFlag", en)).toEqual({ key: "shortcuts.error.noRedFlag" });
    expect(errorKey("network", en)).toEqual({ key: "phone.noAnswer" });
    expect(errorKey("odd", en)).toEqual({ key: "shortcuts.error.other", params: { detail: "odd" } });
  });

  it("reads what the Director says", () => {
    expect(parseDirector(null)).toBeNull();
    expect(parseDirector({ tla: "HAM", held: 1, reason: {} })).toEqual({ tla: "HAM", colour: "", reason: null, held: false, canNext: false });
  });

  it("asks for exactly the actions the core allows", () => {
    const list = /pub enum Act \{([\s\S]*?)\n\}/.exec(read("src-tauri/src/phone.rs"))![1];
    const rust = [...list.matchAll(/^ {4}([A-Z]\w+)/gm)].map(([, n]) => n[0].toLowerCase() + n.slice(1));
    const page = /export type Act =([\s\S]*?);\n\n/.exec(read("src/lib/phone/link.ts"))![1];
    const web = [...page.matchAll(/"(\w+)"/g)].map(([, n]) => n);
    expect(web.sort()).toEqual(rust.sort());
  });
});

describe("what happened while you are away", () => {
  const away: AwayStatus = { ...NO_AWAY, state: "away", since: 1000, sinceLap: 10 };
  const moment = (id: string, at: number) => ({ id, at, lap: 11, tag: "penalty", text: "", detected: false, drivers: [] }) as Moment;
  const stop = (id: string, lap: number) => ({ id, number: "44", tla: "HAM", lap, at: null, pitLaneStart: false }) as unknown as PitStop;

  it("counts from the moment you left until now", () => {
    const rows = missedSoFar(away, [moment("old", 900), moment("new", 2000)], [stop("before", 8), stop("since", 12)], 13);
    expect(rows.map((r) => r.id).sort()).toEqual(["new", "pit|since"]);
    expect(missedSoFar(NO_AWAY, [moment("new", 2000)], [], 13)).toEqual([]);
  });
});
