import { describe, expect, it } from "vitest";
import { codePlace, crashLines, jumpLines, laptimerLines, lastLines, LOG_LIMITS } from "./reportLogs";

/** The code of all files of the sync, without their tests. */
const sync = Object.values(import.meta.glob<string>("../../src-tauri/src/sync/*.rs", { eager: true, query: "?raw", import: "default" }))
  .map((source) => source.split("#[cfg(test)]")[0])
  .join("");

describe("jumps.log in the report", () => {
  it("keeps the lines as Companion writes them", () => {
    const log = [
      "=== 2026-12-10 16:27:43 UTC (computer) step +10 s",
      '  screens: "F1 LIVE", "INTERNATIONAL"; leader "F1 LIVE" at 1:02:03.5',
      "  seek +10.0 s -> expected video 1:02:13.5; MultiViewer answered 1:02:13.4",
      "  result: video 1:02:14.0 = 14:03:11 UTC = -0.3 s from target, 1.2 s after the jump; live timing data lap 12",
      "  ERROR: timingDidNotFollow",
      "  done in 3.4 s",
    ];
    expect(jumpLines(log.join("\n") + "\n\n")).toEqual(log);
  });

  it("knows every word that the sync can write", () => {
    let count = 0;
    for (const [, call] of sync.matchAll(/self\.note\(([\s\S]*?)\);\n/g)) {
      for (const [, text] of call.matchAll(/"((?:[^"\\]|\\.)*)"/g)) {
        // Not a text but a place in the data.
        if (text.startsWith("/")) continue;
        const line = text.replace(/\\"\{\}\\"/g, "1").replace(/(?<=[a-z)])\{\}$/, "").replace(/\{[^}]*\}/g, "1");
        expect(jumpLines(line).join(""), line).not.toContain("…");
        count++;
      }
    }
    expect(count).toBeGreaterThan(25);
  });

  it("leaves out messages, titles and errors that are not its own words", () => {
    expect(jumpLines('=== 2026-12-10 16:27:43 UTC (computer) jump to "CAR 44 (HAM) NOTED - Jan "de" Vries" (lap 12, pit) target 14:03:11 UTC')).toEqual([
      "=== 2026-12-10 16:27:43 UTC (computer) jump to … (lap 12, …) target 14:03:11 UTC",
    ]);
    expect(jumpLines('  screens: "F1 LIVE", "Holiday of Jan"; leader "Holiday of Jan" at 0:01:00.0')).toEqual(['  screens: "F1 LIVE", …; leader … at 0:01:00.0']);
    expect(jumpLines("  ERROR: error sending request for url (http://192.168.1.20:10101/graphql?key=abc)")).toEqual(["  ERROR: … request for … (…)"]);
  });
});

it("keeps the measurements of laptimer.log, without anything else", () => {
  expect(laptimerLines("--- 2026-12-10 16:27:43 UTC (computer) Practice 1\n14:03:11 UTC Q2 #23 ALB lap 3 S1+S2: official 61.123 timer 61.200 diff +0.077\n")).toEqual([
    "--- 2026-12-10 16:27:43 UTC (computer) Practice 1",
    "14:03:11 UTC Q2 #23 … lap 3 S1+S2: official 61.123 timer 61.200 diff +0.077",
  ]);
});

const crash = (why: string, where = "src/pits.rs:415:40") =>
  `=== 2026-12-10 16:27:43 UTC (computer) Companion crashed\n  thread: tokio-rt-worker\n  where: ${where}\n  why: ${why}\n  backtrace:\n   0: companion_for_multiviewer_lib::pits::board::h0123456789abcdef\n             at /Users/jan/Companion/src-tauri/src/pits.rs:415:40\n   1: <alloc::vec::Vec<T> as core::ops::index::Index<I>>::index\n   2: __pthread_start\n\n\n`;

describe("crash.log in the report", () => {
  it("says where and why, with the names of the functions", () => {
    expect(crashLines("half a line of an older crash of jan\n" + crash("index out of bounds: the len is 3 but the index is 4"))).toEqual([
      "=== 2026-12-10 16:27:43 UTC (computer) Companion crashed",
      "  thread: tokio-rt-worker",
      "  where: src/pits.rs:415:40",
      "  why: index out of bounds: the len is 3 but the index is 4",
      "  backtrace:",
      "    0: companion_for_multiviewer_lib::pits::board",
      "    1: <alloc::vec::Vec<T> as core::ops::index::Index<I>>::index",
      "    2: __pthread_start",
    ]);
  });

  it("leaves out what the message holds, also over more lines", () => {
    const text = crashLines(crash('called `Result::unwrap()` on an `Err` value: Os { path: "/Users/jan/x", ip: fe80::1 }\nsecret of jan\n  3: jan')).join("\n");
    expect(text).toContain("why: called `Result::unwrap()` on an `Err` value: …");
    expect(text).not.toMatch(/jan|fe80|secret/);
  });

  it("names a file in the code, never the folder it was in", () => {
    expect(codePlace("/Users/jan/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/tokio-1.48.0/src/runtime/task.rs:12:3")).toBe("tokio-1.48.0/src/runtime/task.rs:12:3");
    expect(codePlace("/rustc/0123abcd/library/core/src/option.rs:1:2")).toBe("library/core/src/option.rs:1:2");
    for (const place of ["/Users/jan/src/a.rs:1:2", "../jan/src/a.rs:1:2", "?"]) expect(codePlace(place)).toBe("…");
  });

  it("keeps the last two crashes", () => {
    const lines = crashLines(crash("one") + crash("two") + crash("explicit panic"));
    expect(lines.filter((l) => l.startsWith("==="))).toHaveLength(2);
    expect(lines.join("\n")).toContain("explicit panic");
  });
});

it("keeps the last lines that fit", () => {
  const lines = Array.from({ length: 500 }, (_, i) => `line ${i}`);
  expect(lastLines(lines, { lines: 3, chars: 1000 })).toEqual(["line 497", "line 498", "line 499"]);
  expect(lastLines(lines, { lines: 3, chars: 18 })).toEqual(["line 498", "line 499"]);
  expect(Object.values(LOG_LIMITS).reduce((sum, l) => sum + l.chars, 0)).toBeLessThan(28_000);
});
