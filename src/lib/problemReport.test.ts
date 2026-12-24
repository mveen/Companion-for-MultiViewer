import { describe, expect, it } from "vitest";
import { problemReport, scrub, settingLines, type ReportInput } from "./problemReport";
import { DEFAULT_SETTINGS, normalizeSettings, type Settings } from "./settings";

const INPUT: ReportInput = {
  now: new Date("2026-12-24T12:05:33Z"),
  build: { version: "0.1.0", build: 312, branch: "main", commit: "abc1234", dirty: false, builtAt: "2026-12-20T10:00:00Z" },
  locale: "nl",
  data: { macOs: "26.1 (25B78)", processor: "aarch64", logs: { crash: "", jumps: "=== 2026-12-10 16:27:43 UTC (computer) step +10 s\n", laptimer: "" } },
  connection: { kind: "connected" },
  sessionType: { kind: "race", id: "1|x|race|Race" },
  dataIssues: ["drivers", "something new of jan"],
  sync: { enabled: true, lead: "F1 LIVE", following: "F1 LIVE", state: "ready", titles: ["F1 LIVE", "VER"], followers: 1, lastSync: null, live: false, canReturn: false },
  windows: { visible: { racecontrol: true, sectors: true, crash: false, jan: true }, placing: ["sectors"], onTop: {} },
  setups: 2,
  phone: { enabled: true, error: null, phones: 1 },
  lights: { bridge: { name: "Jan's Bridge", model: "BSB002", address: "192.168.1.20" }, error: "unreachable", showing: null },
  settings: DEFAULT_SETTINGS,
};

/** Everything that must never be in it, wherever it turns up. */
const SECRETS = {
  home: "/Users/jan.devries/Documents",
  name: "Jan de Vries",
  ipv4: "192.168.1.20",
  ipv6: "fe80::1c2d:3eff:fe4a:5b6c",
  mail: "jan@example.org",
  key: "kX9vQ2mT7bR4nZ8wY1cL6pD3sF5gH0jA-_eUiOqWxEr",
  hueKey: "3f8a1c5e7b9d2f4a6c8e0b1d3f5a7c9e",
};
const ALL = Object.values(SECRETS).join(" ");
const expectClean = (text: string) => {
  for (const [what, secret] of Object.entries(SECRETS)) for (const part of secret.split(/[ /]/).filter((p) => p.length > 3 && p !== "Users" && p !== "Documents")) expect(text, what).not.toContain(part);
};

describe("the problem report", () => {
  it("says what helps to find the cause", () => {
    expect(problemReport(INPUT)).toBe(`Companion for MultiViewer: problem report
Made: 2026-12-24 12:05 UTC
Companion: v0.1.0 (build 312)
macOS: 26.1 (25B78), aarch64
Language: nl
MultiViewer: connected (Companion does not know its version)
Session: race
Screens: 2, replay or none, sync ready
Data not as expected: drivers
Open windows: racecontrol, sectors (being placed)
Setups: 2
Phone: on, 1 connected
Hue Bridge: paired, error unreachable

--- settings that differ from the default ---
(none)

--- crash.log ---
(empty)

--- jumps.log ---
=== 2026-12-10 16:27:43 UTC (computer) step +10 s

--- laptimer.log ---
(empty)`);
  });

  it("works with nothing known", () => {
    const text = problemReport({ ...INPUT, data: null, connection: null, sessionType: null, dataIssues: null, sync: null, phone: null, lights: null });
    expect(text).toContain("(could not be read)");
    expect(text).not.toMatch(/undefined|null|NaN/);
  });

  it("holds no key, address, name or folder, wherever it comes from", () => {
    const log = `${ALL}\n"${ALL}"\n  ERROR: ${ALL}\n=== 2026-12-10 16:27:43 UTC (computer) Companion crashed\n  thread: ${ALL}\n  where: ${ALL}\n  why: ${ALL}\n${ALL}\n  backtrace:\n   0: ${ALL}\n   1: a::b ${SECRETS.ipv4} ${SECRETS.ipv6} ${SECRETS.key}\n`;
    const text = problemReport({
      ...INPUT,
      build: { ...INPUT.build, branch: ALL },
      locale: ALL,
      data: { macOs: ALL, processor: ALL, logs: { crash: log, jumps: log, laptimer: log } },
      connection: { kind: "disconnected", reason: ALL },
      sessionType: { kind: ALL, id: ALL },
      dataIssues: [ALL],
      sync: { ...INPUT.sync!, lead: ALL, following: ALL, titles: [ALL], state: ALL as never },
      windows: { visible: { [ALL]: true }, placing: [ALL], onTop: {} },
      phone: { enabled: true, error: ALL, phones: 1 },
      lights: { bridge: { name: ALL, model: ALL, address: ALL }, error: ALL as never, showing: null },
      settings: normalizeSettings({ syncLead: SECRETS.name, lights: { enabled: true, group: SECRETS.hueKey, base: { kind: "scene", id: SECRETS.hueKey, smart: false } } }),
    });
    expectClean(text);
    expect(text).toContain("syncLead: another screen");
    expect(text).toContain("lights: on, room chosen, goes back to scene");
  });

  it("only names a known reason for no connection", () => {
    const line = (reason: string) => problemReport({ ...INPUT, connection: { kind: "disconnected", reason } });
    expect(line("HTTP 500 Internal Server Error")).toContain("MultiViewer: disconnected (HTTP 500) (");
    expect(line("GraphQL: Cannot query field jan")).toContain("MultiViewer: disconnected (question refused) (");
    expect(line("error sending request for url (http://127.0.0.1:10101/)")).toContain("MultiViewer: disconnected (Comp");
  });

  it("fits in an issue, also with full logs", () => {
    const jumps = "  now: video 1:02:03.5 = 14:03:11 UTC (learned offset)\n".repeat(5000);
    const crash = `=== 2026-12-10 16:27:43 UTC (computer) Companion crashed\n  backtrace:\n${"   0: a::b::c_long_name_of_a_function\n".repeat(500)}`.repeat(20);
    expect(problemReport({ ...INPUT, data: { ...INPUT.data!, logs: { crash, jumps, laptimer: jumps } } }).length).toBeLessThan(30_000);
  });
});

describe("the settings in the report", () => {
  it("are only those that were changed", () => {
    const settings = normalizeSettings({
      ...DEFAULT_SETTINGS,
      drivers: ["44", "", "1", ""],
      battle: { ...DEFAULT_SETTINGS.battle, nowGap: 0.8 },
      shortcuts: { ...DEFAULT_SETTINGS.shortcuts, pauseAll: "" },
      appearance: "light",
    });
    expect(settingLines(settings)).toEqual(["drivers: 2 chosen", "battle: nowGap 0.8", "appearance: light", "shortcuts: pauseAll off"]);
  });

  it("leave out a setting this list does not know", () => {
    const settings = { ...DEFAULT_SETTINGS, newSetting: SECRETS.key, battle: { ...DEFAULT_SETTINGS.battle, note: SECRETS.name } } as Settings;
    expect(settingLines(settings)).toEqual([]);
    expect(problemReport({ ...INPUT, settings })).toBe(problemReport(INPUT));
  });

  it("show no text where a number or a choice belongs", () => {
    const odd = Object.fromEntries(Object.entries(DEFAULT_SETTINGS).map(([key, value]) => [key, typeof value === "object" ? value : ALL])) as unknown as Settings;
    expectClean(settingLines(odd).join("\n"));
  });
});

describe("the second look at the finished text", () => {
  it.each(Object.entries(SECRETS).filter(([what]) => what !== "name"))("removes a loose %s", (_, secret) => expectClean(scrub(`before ${secret} after (${secret}), "${secret}"`)));

  it("removes addresses with a port, and short ones", () => {
    expect(scrub("http://10.0.0.7:10133/ [::1] 2001:db8::7 aa:bb:cc:dd:ee:0f")).toBe("http://…:10133/ […] … …");
    expect(scrub("/home/jan/x and /Users/Jan de Vries/Library")).toBe("~/x and ~/Library");
  });

  it("leaves times, versions and names of functions alone", () => {
    const text = "2026-12-10 16:27:43 UTC, video 1:02:03.5, tokio-1.48.0/src/a.rs:12:3, core::f64::abs, <a::b as c::d>::add, companion_for_multiviewer_lib::pits::board_of_everything";
    expect(scrub(text)).toBe(text);
  });
});
