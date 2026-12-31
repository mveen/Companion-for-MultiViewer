// The daily check (tools/health-check.mjs) without network: what counts as a good answer,
// when it looks again, and which issues it opens and closes.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  attempt, CIRCUITS_URL, closedForLiveSession, explain, F1TV_URL, isNewer, ISSUES, issueBody, issueChanges, judgeCircuit, judgeDownload,
  isGone, judgeF1tv, judgeFeed, judgeLap, judgeSeason, linksIn, judgeMapStyle, judgeMultiViewer, judgeOutlook, judgeRadar, judgeRainViewer, LABEL, MAP_STYLE_URL,
  OPENF1_URL, parseVersion, RAINVIEWER_URL, runChecks, summary, tagFromRedirect, updateIssues,
  firstFeed,
} from "../../tools/health-check.mjs";
import known from "../../tools/data/multiviewer-version.json";
import { REAL_MANIFEST_URL } from "./radar/rainviewer";

const source = (path: string): string => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

describe("the answers of the outside services", () => {
  it("asks at the addresses the app uses", () => {
    expect(source("src-tauri/src/openf1.rs")).toContain(`"${OPENF1_URL}"`);
    expect(source("src-tauri/src/live_session.rs")).toContain(`"${F1TV_URL}"`);
    expect(source("src-tauri/src/circuits.rs")).toContain(`"${CIRCUITS_URL}"`);
    expect(source("src/lib/radar/basemap.ts")).toContain(`"${MAP_STYLE_URL}"`);
    expect(RAINVIEWER_URL).toBe(REAL_MANIFEST_URL);
  });

  it("OpenF1: a lap has every field the app reads", () => {
    const lap = {
      driver_number: 1, lap_number: 5, lap_duration: 89.695, duration_sector_1: 18.142, duration_sector_2: 38.529,
      duration_sector_3: 33.024, is_pit_out_lap: false,
    };
    expect(judgeLap([lap])).toEqual([]);
    expect(judgeLap([])).toHaveLength(1);
    expect(judgeLap({ detail: "No results found." })).toHaveLength(1);
    expect(judgeLap([{ ...lap, lap_duration: "89.695" }])).toEqual(["Field `lap_duration` is missing or has another form."]);
  });

  it("OpenF1: closed during a live session is not a fault, a closed service is", () => {
    expect(closedForLiveSession(401, "Live F1 session in progress")).toBe(true);
    expect(closedForLiveSession(401, "Unauthorised")).toBe(false);
    expect(closedForLiveSession(500, "Live F1 session in progress")).toBe(false);
  });

  it("F1 TV: a Formula 1 session somewhere on the page", () => {
    const page = (metadata: object) => ({ resultObj: { containers: [{ metadata: {} }, { metadata }] } });
    const session = { contentId: 1000004712, contentSubtype: "REPLAY", emfAttributes: { Series: "FORMULA 1", sessionStartDate: 1639314000000, sessionEndDate: "1639321200000" } };
    expect(judgeF1tv(page(session))).toEqual([]);
    expect(judgeF1tv(page({ ...session, contentId: null }))).toHaveLength(1);
    expect(judgeF1tv(null)).toHaveLength(1);
  });

  it("circuit data: a line, a rotation and every marshal sector", () => {
    const x = Array.from({ length: 60 }, (_, i) => i * 1.5);
    const marshalSectors = [3, 1, 2].map((number) => ({ number, trackPosition: { x: 1, y: 2 } }));
    const good = { x, y: x, rotation: 92, marshalSectors };
    expect(judgeCircuit(good)).toEqual([]);
    expect(judgeCircuit({ ...good, y: x.slice(1) })).toHaveLength(1);
    expect(judgeCircuit({ ...good, marshalSectors: marshalSectors.slice(0, 2) })).toHaveLength(1);
    expect(judgeCircuit({ ...good, marshalSectors: [] })).toHaveLength(1);
    expect(judgeCircuit(null)).toHaveLength(3);
  });

  it("radar: a recent image, and a forecast from LibreWXR", () => {
    const past = [{ time: 1200, path: "/v2/radar/1200" }, { time: 600, path: "/v2/radar/600" }];
    const nowcast = [{ time: 1800, path: "/v2/radar/nowcast_1" }];
    const now = 1800 * 1000;
    expect(judgeRadar({ radar: { past, nowcast } }, now)).toEqual([]);
    expect(judgeRadar({ radar: { past } }, now)).toEqual(["No forecast images in the list."]);
    expect(judgeRadar({ radar: { past: [{ time: 1200, path: "https://elsewhere.example" }] } }, now)).toHaveLength(1);
    expect(judgeRadar({ radar: { past, nowcast } }, now + 3 * 3600 * 1000)).toEqual(["The newest radar image is 190 minutes old."]);
    expect(judgeRainViewer({ radar: { past } }, now)).toEqual([]);
    expect(judgeRainViewer({ radar: { past } }, now + 3 * 3600 * 1000)).toHaveLength(1);
    expect(judgeRainViewer({}, now)).toHaveLength(1);
  });

  it("forecast: rain from the circuit's own model and a chance of rain", () => {
    const time = [900, 1800];
    const body = {
      minutely_15: { time, precipitation_best_match: [0, 0], precipitation_icon_seamless: [0, 0.1] },
      hourly: { time: [3600], precipitation_probability_best_match: [40] },
    };
    expect(judgeOutlook(body, "icon_seamless")).toEqual([]);
    expect(judgeOutlook(body, "another_model")).toHaveLength(1);
    expect(judgeOutlook({ ...body, hourly: {} }, "icon_seamless")).toEqual(["No chance of rain in the answer."]);
    expect(judgeOutlook({ error: true }, "icon_seamless")).toHaveLength(1);
  });

  it("map: a style with sources and layers", () => {
    const style = { version: 8, sources: { map: { type: "vector", url: "https://example.org" } }, layers: [{ id: "a" }] };
    expect(judgeMapStyle(style)).toEqual([]);
    expect(judgeMapStyle({ ...style, sources: { map: { type: "vector" } } })).toHaveLength(1);
    expect(judgeMapStyle({})).toHaveLength(3);
  });
});

describe("the published version", () => {
  const signature = btoa("untrusted comment: signature from tauri secret key\nabc");
  const url = "https://github.com/o/r/releases/download/v0.1.336/x.app.tar.gz";
  const feed = { version: "0.1.336", platforms: { "darwin-aarch64": { url, signature } } };

  it("latest.json fits the newest release", () => {
    const tag = tagFromRedirect("https://github.com/o/r/releases/download/v0.1.336/latest.json");
    expect(tag).toBe("v0.1.336");
    expect(judgeFeed(feed, tag)).toEqual([]);
  });

  it("names what is wrong", () => {
    expect(judgeFeed(feed, "v0.1.337")).toHaveLength(1);
    expect(judgeFeed(feed, tagFromRedirect(null))).toHaveLength(1);
    expect(judgeFeed({ ...feed, version: "newest" }, "v0.1.336")).toEqual(["`latest.json` has no valid version."]);
    expect(judgeFeed({ ...feed, platforms: {} }, "v0.1.336")).toHaveLength(1);
    const update = (change: object) => ({ ...feed, platforms: { "darwin-aarch64": { url, signature, ...change } } });
    expect(judgeFeed(update({ signature: "" }), "v0.1.336")).toHaveLength(1);
    expect(judgeFeed(update({ url: "http://elsewhere.example/x" }), "v0.1.336")).toHaveLength(1);
    expect(judgeFeed(update({ url: url.replace("336", "335") }), "v0.1.336")).toHaveLength(1);
  });

  it("the files are there and not empty", () => {
    expect(judgeDownload("The .dmg", 200, 5_000_000)).toEqual([]);
    expect(judgeDownload("The .dmg", 200, null)).toEqual([]);
    expect(judgeDownload("The .dmg", 200, 12)).toHaveLength(1);
    expect(judgeDownload("The .dmg", 404, null)).toEqual(["The .dmg cannot be downloaded (HTTP 404)."]);
  });
});

describe("a new version of MultiViewer", () => {
  it("remembers which version was tried", () => {
    expect(parseVersion(known.version)).not.toBeNull();
    expect(known.checked).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });

  it("compares versions as numbers", () => {
    expect(isNewer("2.18.1", "2.18.0")).toBe(true);
    expect(isNewer("2.9.9", "2.18.0")).toBe(false);
    expect(isNewer("3.0.0", "2.18.0")).toBe(true);
    expect(isNewer("2.18.0", "2.18.0")).toBe(false);
  });

  it("tells news apart from an unreadable list", () => {
    const tried = { version: "2.18.0", checked: "2026-12-14" };
    const statuses = (release: unknown) => judgeMultiViewer(release, tried).map((r: { status: string }) => r.status);
    expect(statuses({ version: "2.18.0" })).toEqual(["ok", "ok"]);
    expect(statuses({ version: "2.18.1" })).toEqual(["ok", "new"]);
    expect(statuses({ version: "2.18.1 @someone" })).toEqual(["problem", "unknown"]);
    expect(statuses(null)).toEqual(["problem", "unknown"]);
  });
});

describe("the links in the documentation", () => {
  it("finds them in text and pictures, not in examples", () => {
    const text = 'See [a](https://a.example/x#top) and <img src="https://b.example/">, not [c](c.md).\n```\n[d](https://d.example)\n```';
    expect(linksIn(text)).toEqual(["https://a.example/x", "https://b.example/"]);
  });

  it("only a page that is really gone counts", () => {
    expect([{ status: 404 }, { status: 410 }, { code: "ENOTFOUND" }].every(isGone)).toBe(true);
    expect([{ status: 200 }, { status: 403 }, { status: 429 }, { status: 503 }, { code: "ECONNRESET" }, {}].some(isGone)).toBe(false);
  });
});

describe("the checks before the season", () => {
  const status = (date: string, season: number) => judgeSeason(new Date(date), { season })[0].status;

  it("are due from February, until the year is filled in", () => {
    expect(status("2027-01-31T12:00:00Z", 2026)).toBe("ok");
    expect(status("2027-02-01T06:17:00Z", 2026)).toBe("new");
    expect(status("2027-09-01T06:17:00Z", 2026)).toBe("new");
    expect(status("2027-02-02T06:17:00Z", 2027)).toBe("ok");
  });
});

describe("looking again", () => {
  type Result = { issue: string; status: string; details: string[] };
  /** Gives these statuses one by one. */
  const check = (...statuses: string[]) => ({
    issues: ["map"],
    run: async (): Promise<Result[]> => {
      const status = statuses.shift();
      if (!status) throw new Error("asked too often");
      return [{ issue: "map", status, details: [] }];
    },
  });
  const run = async (statuses: string[], secondTryMs: number) => {
    const waits: number[] = [];
    const results = await runChecks([check(...statuses)], { secondTryMs, wait: async (ms: number) => void waits.push(ms) });
    return { status: results[0].status, waits };
  };

  it("asks once when it is good", async () => {
    expect(await run(["ok"], 600_000)).toEqual({ status: "ok", waits: [] });
    expect(await run(["new"], 600_000)).toEqual({ status: "new", waits: [] });
  });

  it("asks again after a short and after a long pause", async () => {
    expect(await run(["problem", "ok"], 600_000)).toEqual({ status: "ok", waits: [5000] });
    expect(await run(["problem", "problem", "ok"], 600_000)).toEqual({ status: "ok", waits: [5000, 600_000] });
    expect(await run(["problem", "problem", "problem", "problem"], 600_000)).toEqual({ status: "problem", waits: [5000, 600_000, 5000] });
    expect(await run(["problem", "problem"], 0)).toEqual({ status: "problem", waits: [5000] });
  });

  it("a check that breaks off is a problem, told in our own words", async () => {
    const broken = { issues: ["versions", "multiviewer"], run: async () => { throw new TypeError("secret @someone"); } };
    expect(await attempt(broken)).toEqual([
      { issue: "versions", status: "problem", details: ["No connection."] },
      { issue: "multiviewer", status: "unknown", details: [] },
    ]);
    expect(explain(new SyntaxError("Unexpected token <"))).toBe("The answer is not valid JSON.");
    expect(explain(Object.assign(new Error("x"), { name: "TimeoutError" }))).toBe("No answer within 20 seconds.");
    expect(explain(Object.assign(new Error("x"), { cause: { code: "ENOTFOUND" } }))).toBe("No connection (ENOTFOUND).");
  });
});

describe("the issues", () => {
  const result = (issue: string, status: string) => ({ issue, status, details: ["Something."] });
  const titles = ISSUES as Record<string, { title: string }>;

  it("every kind of problem has its own title", () => {
    const all = Object.values(titles).map((i) => i.title);
    expect(new Set(all).size).toBe(all.length);
  });

  it("opens what is not open yet, closes what is good again, and leaves the unknown alone", () => {
    const open = ["map", "radar", "openf1"].map((issue, i) => ({ number: i + 1, title: titles[issue].title }));
    const results = [result("map", "problem"), result("radar", "ok"), result("openf1", "unknown"), result("forecast", "problem"), result("download", "ok")];
    expect(issueChanges(results, open)).toEqual({ toOpen: [results[3]], toClose: [2] });
  });

  it("sends them with gh, the text through standard input", () => {
    const calls: { args: string[]; input?: string }[] = [];
    updateIssues([result("multiviewer", "new"), result("map", "ok")], (args: string[], input?: string) => {
      calls.push({ args, input });
      return args[1] === "list" ? JSON.stringify([{ number: 7, title: titles.map.title }]) : "";
    });
    expect(calls.map((c) => c.args.slice(0, 2).join(" "))).toEqual(["issue list", "label create", "issue create", "issue close"]);
    expect(calls[2].args).toEqual(["issue", "create", "--title", titles.multiviewer.title, "--label", LABEL, "--body-file", "-"]);
    expect(calls[2].input).toContain("node tools/mv-check.mjs");
    expect(calls[2].input).toContain("tools/data/multiviewer-version.json");
    expect(calls[3].args[2]).toBe("7");
  });

  it("changes nothing on GitHub when all is well", () => {
    const calls: string[][] = [];
    updateIssues([result("map", "ok")], (args: string[]) => (calls.push(args), "[]"));
    expect(calls).toHaveLength(1);
  });

  it("shows every result in the summary", () => {
    expect(summary([result("map", "problem")])).toContain("| OpenFreeMap | **Problem** | Something. |");
    expect(issueBody(result("map", "problem"))).toContain("src/lib/radar/basemap.ts");
  });
});

describe("the address of the updates", () => {
  const answers = (good: string[]) => async (url: string) => ({ ok: good.includes(url) }) as Response;

  it("is the first one that has a version, like in the app", async () => {
    expect(await firstFeed(["new", "old"], answers(["new", "old"]))).toBe("new");
    expect(await firstFeed(["new", "old"], answers(["old"]))).toBe("old");
  });
});
