// Looks from the outside whether everything Companion depends on still works. GitHub runs it
// every day (.github/workflows/health.yml); it does not need MultiViewer or a Mac.
//
//   node tools/health-check.mjs                  # prints a summary; exit code 1 when something is wrong
//   node tools/health-check.mjs --second-try 10  # looks again after 10 minutes at what failed
//   node tools/health-check.mjs --issues         # also opens and closes GitHub issues (needs `gh`)
//   node tools/health-check.mjs --links          # looks at the links as well, on any day
//
// What it checks:
//  - the outside services answer in the form the app reads: one small request each;
//  - the published version can be downloaded, latest.json fits it, and every file has the
//    checksum that was signed with the key for updates;
//  - whether MultiViewer has a newer version than the one last tried with Companion
//    (tools/data/multiviewer-version.json);
//  - on the first of the month: whether the links to the internet in the documentation still work;
//  - from February: whether the checks before the new season were done (tools/data/season.json).
//
// With `--issues`, every kind of problem has one issue with a fixed title. It is opened when
// that issue is not open yet, and closed when the check is good again. The exit code is then
// only 1 when the issues could not be updated: the issue is the message, not a red run.
//
// Nothing an outside service writes ends up in an issue, except version numbers in a strict form.

import { execFileSync } from "node:child_process";
import { appendFileSync, readdirSync, readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { circuitByKey } from "../src/lib/radar/circuits.ts";
import { ageMinutes, latestObserved, MANIFEST_URL, parseManifest, readList } from "../src/lib/radar/frames.ts";
import { outlookUrl, parseOutlook } from "../src/lib/radar/outlook.ts";
import { CHECKSUMS, CHECKSUMS_SIGNATURE, checkSignature, parseChecksums, sha256, signedVersion } from "./checksums.mjs";
import { FIXED_DMG, PLATFORM } from "./release.mjs";
import { SBOM } from "./sbom.mjs";

const ROOT = new URL("../", import.meta.url);
const readJson = (path) => JSON.parse(readFileSync(new URL(path, ROOT), "utf8"));

const TIMEOUT_S = 20;
/** For a whole file of several megabytes. */
const DOWNLOAD_TIMEOUT_S = 120;
const RETRY_AFTER_MS = 5_000;
const USER_AGENT = "health-check/1.0";
export const LABEL = "health-check";

// The app's own addresses, as far as they cannot be imported here. A test compares them with the code.
export const OPENF1_URL = "https://api.openf1.org/v1";
export const CIRCUITS_URL = "https://api.multiviewer.app/api/v1/circuits";
export const F1TV_URL = "https://f1tv.formula1.com/2.0/A/ENG/WEB_DASH/ALL/PAGE/395/F1_TV_Pro_Annual/2";
export const RAINVIEWER_URL = "https://api.rainviewer.com/public/weather-maps.json";
export const MAP_STYLE_URL = "https://tiles.openfreemap.org/styles/dark";
/** MultiViewer's own list of versions; Homebrew follows the same one. */
export const MULTIVIEWER_URL = "https://api.multiviewer.app/api/v1/releases/latest";

/** Abu Dhabi 2025, the race: one lap of one car is the smallest useful question. */
const LAP_QUERY = "/laps?session_key=9839&driver_number=1&lap_number=5";
/** Zandvoort. */
const CIRCUIT = "/55/2026";
/** Spa-Francorchamps: a circuit with its own forecast model. */
const FORECAST_CIRCUIT = /** @type {import("../src/lib/radar/circuits.ts").Circuit} */ (circuitByKey(7));

// ---- Judging, without network (covered by src/lib/healthCheck.test.ts) ----
// Every judge returns what is wrong, as a list of short sentences. Empty means good.

const isNumber = (v) => typeof v === "number" && Number.isFinite(v);

/** The fields src-tauri/src/openf1.rs reads from a lap. */
export function judgeLap(body) {
  const lap = Array.isArray(body) ? body[0] : null;
  if (!lap) return ["No laps in the answer."];
  const numbers = ["driver_number", "lap_number", "lap_duration", "duration_sector_1", "duration_sector_2", "duration_sector_3"];
  const wrong = numbers.filter((k) => !isNumber(lap[k]));
  if (typeof lap.is_pit_out_lap !== "boolean") wrong.push("is_pit_out_lap");
  return wrong.map((k) => `Field \`${k}\` is missing or has another form.`);
}

/** The start page has Formula 1 sessions, live or not, with the fields src-tauri/src/live_session.rs reads. */
export function judgeF1tv(body) {
  const whole = (v) => /^\d+$/.test(String(v));
  const good = (item) => {
    const { contentId, contentSubtype, emfAttributes: emf } = item.metadata ?? {};
    return typeof contentSubtype === "string" && emf?.Series === "FORMULA 1" && [contentId, emf.sessionStartDate, emf.sessionEndDate].every(whole);
  };
  const found = (v) => v !== null && typeof v === "object" && (good(v) || Object.values(v).some(found));
  return found(body) ? [] : ["No Formula 1 session with a number, a start and an end."];
}

/** The same demands as `track_shape` in src-tauri/src/circuits.rs. */
export function judgeCircuit(body) {
  const problems = [];
  const { x, y, marshalSectors, rotation } = body ?? {};
  const line = (v) => Array.isArray(v) && v.length >= 50 && v.length <= 5000 && v.every(isNumber);
  if (!line(x) || !line(y) || x.length !== y.length) problems.push("The line of the circuit (`x`, `y`) is missing or has another form.");
  if (!isNumber(rotation)) problems.push("Field `rotation` is missing or has another form.");
  const sectors = Array.isArray(marshalSectors) ? marshalSectors : [];
  const placed = new Set(
    sectors.filter((s) => isNumber(s?.trackPosition?.x) && isNumber(s?.trackPosition?.y)).map((s) => s.number),
  );
  const count = Math.max(0, ...sectors.map((s) => s?.number).filter(isNumber));
  const complete = count >= 1 && count <= 200 && Array.from({ length: count }, (_, i) => i + 1).every((n) => placed.has(n));
  if (!complete) problems.push("The marshal sectors (`marshalSectors`) are missing or incomplete.");
  return problems;
}

/** Much later than the app's own warning (30 minutes): this is about a service that has stopped. */
const RADAR_OLD_MINUTES = 120;

function judgeAge(newest, nowMs) {
  const age = ageMinutes(newest, nowMs);
  return age > RADAR_OLD_MINUTES ? [`The newest radar image is ${age} minutes old.`] : [];
}

export function judgeRadar(body, nowMs) {
  const frames = parseManifest(body);
  if (frames.length === 0) return ["No usable radar images in the list."];
  const problems = judgeAge(frames[latestObserved(frames)].time, nowMs);
  if (!frames.some((f) => f.forecast)) problems.push("No forecast images in the list.");
  return problems;
}

export function judgeRainViewer(body, nowMs) {
  const times = readList(body?.radar?.past, false).map((f) => f.time);
  return times.length === 0 ? ["No usable radar images in the list."] : judgeAge(Math.max(...times), nowMs);
}

export function judgeOutlook(body, model) {
  const outlook = parseOutlook(body, model);
  if (!outlook) return ["No rain per quarter of an hour in the answer."];
  const problems = [];
  if (outlook.fallback) problems.push(`Nothing from the weather model \`${model}\`, only the general forecast.`);
  if (!outlook.chance.some((p) => p.value !== null)) problems.push("No chance of rain in the answer.");
  return problems;
}

/** What MapLibre needs to draw the map. */
export function judgeMapStyle(body) {
  const problems = [];
  if (body?.version !== 8) problems.push("It is not a map style of version 8.");
  const sources = Object.values(body?.sources ?? {});
  if (sources.length === 0 || !sources.every((s) => s?.url || s?.tiles?.length)) problems.push("The map sources are missing.");
  if (!Array.isArray(body?.layers) || body.layers.length === 0) problems.push("The map layers are missing.");
  return problems;
}

/** Three numbers, or null. Strict, because this text goes into an issue. */
export function parseVersion(text) {
  const parts = typeof text === "string" ? /^(\d{1,6})\.(\d{1,6})\.(\d{1,6})$/.exec(text) : null;
  return parts ? parts.slice(1).map(Number) : null;
}

export function isNewer(version, known) {
  const [a, b] = [parseVersion(version), parseVersion(known)];
  if (!a || !b) throw new Error(`not a version: ${a ? known : version}`);
  const at = a.findIndex((n, i) => n !== b[i]);
  return at >= 0 && a[at] > b[at];
}

/** latest.json, next to the tag of the release it came from. */
export function judgeFeed(feed, tag) {
  const problems = [];
  const version = parseVersion(feed?.version) ? feed.version : null;
  if (!version) problems.push("`latest.json` has no valid version.");
  else if (tag !== `v${version}`) problems.push(`\`latest.json\` says ${version}, but that is not the tag of the newest release.`);
  const update = feed?.platforms?.[PLATFORM];
  if (!update) return [...problems, `\`latest.json\` has nothing for \`${PLATFORM}\`.`];
  // Tauri's signature is a minisign file in base64.
  const signature = typeof update.signature === "string" ? Buffer.from(update.signature, "base64").toString("utf8") : "";
  if (!signature.startsWith("untrusted comment:")) problems.push("The signature in `latest.json` is missing or has another form.");
  if (!updateUrl(feed)) problems.push("`latest.json` has no valid address for the update.");
  else if (version && !update.url.includes(`/releases/download/v${version}/`)) problems.push("The address of the update belongs to another version.");
  return problems;
}

/** The address of the update, only when it is on GitHub. */
export function updateUrl(feed) {
  const url = feed?.platforms?.[PLATFORM]?.url;
  return typeof url === "string" && url.startsWith("https://github.com/") ? url : null;
}

/** The tag in the address GitHub sends `releases/latest/download/…` on to. */
export function tagFromRedirect(location) {
  return /\/releases\/download\/([^/]+)\//.exec(location ?? "")?.[1] ?? null;
}

/** Smaller than this, a download is broken. The real ones are several megabytes. */
const MIN_DOWNLOAD_BYTES = 1_000_000;

export function judgeDownload(name, status, bytes) {
  if (status !== 200) return [`${name} cannot be downloaded (HTTP ${status}).`];
  return bytes !== null && bytes < MIN_DOWNLOAD_BYTES ? [`${name} is only ${bytes} bytes.`] : [];
}

/**
 * The signed list of checksums of a release. A good list also has to name every file that
 * matters, or a changed file could go unnoticed by leaving it out.
 */
export function judgeChecksums({ list, signature, pubkey, version, needed }) {
  const comment = checkSignature(Buffer.from(list), signature, pubkey);
  if (comment === null) return ["The signature of the checksums does not fit the key for updates."];
  if (signedVersion(comment) !== version) return ["The checksums were signed for another version."];
  const sums = parseChecksums(list);
  if (!sums) return ["The list of checksums has another form."];
  return needed.filter((name) => !sums.has(name)).map((name) => `${name} has no checksum.`);
}

/** Compares every file in the list with what is downloaded now. `get` gives its bytes. */
export async function wrongFiles(sums, get) {
  const wrong = [];
  for (const [name, sum] of sums) {
    if (sha256(await get(name)) !== sum) wrong.push(`${name} has another checksum than the one that was signed.`);
  }
  return wrong;
}

/** The addresses on the internet in a document, without code: that holds examples. */
export function linksIn(text) {
  const links = text.replace(/```[\s\S]*?```/g, "").matchAll(/(?:\]\(|(?:href|src)=")(https:\/\/[^\s)"]+)/g);
  return [...links].map((m) => m[1].split("#")[0]);
}

/**
 * Only an answer that says the page is gone, or a name that no longer exists, is a broken link.
 * Anything else can be a website that is busy or does not like programs.
 * @param {{ status?: number, code?: string }} answer
 */
export function isGone({ status, code }) {
  return status === 404 || status === 410 || code === "ENOTFOUND";
}

/** The season's checks are due from 1 February, until `season.json` names this year. */
export function judgeSeason(now, known) {
  const year = now.getUTCFullYear();
  const due = known.season < year && now.getUTCMonth() >= 1;
  return [{ issue: "season", status: due ? "new" : "ok", details: due ? [`The season of ${year} starts soon.`] : [] }];
}

// ---- The kinds of problem: one issue each, with a fixed title ----

const service = (name, use, code) => ({
  name,
  title: `${name} no longer answers as Companion expects`,
  text: `Companion uses it for ${use}. Look at the answer and compare it with \`${code}\`.`,
});

export const ISSUES = {
  openf1: service("OpenF1", "missing laps in a replay, long runs and moments", "src-tauri/src/openf1.rs"),
  f1tv: service("F1 TV", "opening the live session in MultiViewer", "src-tauri/src/live_session.rs"),
  circuits: service("MultiViewer circuit data", "the shape and marshal sectors of the circuit", "src-tauri/src/circuits.rs"),
  radar: service("LibreWXR", "the rain radar", "src/lib/radar/frames.ts"),
  rainviewer: service("RainViewer", "the radar of the past at five circuits", "src/lib/radar/rainviewer.ts"),
  forecast: service("Open-Meteo", "the rain outlook", "src/lib/radar/outlook.ts"),
  map: service("OpenFreeMap", "the map under the radar", "src/lib/radar/basemap.ts"),
  download: {
    name: "Published version",
    title: "The published version cannot be downloaded or updated properly",
    text: "New users and the update check in the app depend on this. Look at the newest release and its `latest.json`; `docs/releasing.md` says how it should be.",
  },
  versions: service("MultiViewer version list", "nothing in the app, only for this daily check", "tools/health-check.mjs"),
  multiviewer: {
    name: "MultiViewer version",
    title: "Try Companion with the new version of MultiViewer",
    text: [
      "1. Update MultiViewer on the Mac and open a replay.",
      "2. Run `node tools/mv-check.mjs`. It changes nothing.",
      "3. Solve what it reports, or make an issue of it.",
      "4. Put the version you tried and the date in `tools/data/multiviewer-version.json`.",
      "",
      "There may be an even newer version by the time you read this; trying the newest is enough.",
    ].join("\n"),
  },
  links: {
    name: "Links in the documentation",
    title: "Links in the documentation no longer work",
    text: "Replace or remove them. The links are looked at again on the first of the month.",
  },
  season: {
    name: "Checks before the season",
    title: "Do the checks before the new season",
    text: [
      "1. Make the pit loss per circuit again with `node tools/pit-loss-history.mjs` and `node tools/pit-loss-openf1.mjs`.",
      "2. New or changed circuits: `src/lib/radar/circuits.ts`.",
      "3. Changed F1 rules, such as tyres, qualifying and sprints.",
      "4. The terms of the sources in `docs/data-sources.md`.",
      "5. Put the year in `tools/data/season.json`.",
    ].join("\n"),
  },
};

// ---- Asking ----

/** A problem we can describe ourselves; its message may be shown. */
class Unexpected extends Error {}

/**
 * @param {string} url
 * @param {RequestInit & { seconds?: number }} options
 */
async function ask(url, { seconds = TIMEOUT_S, ...options } = {}) {
  return fetch(url, {
    ...options,
    headers: { "user-agent": USER_AGENT },
    signal: AbortSignal.timeout(seconds * 1000),
  });
}

async function askJson(url) {
  const response = await ask(url);
  if (!response.ok) throw new Unexpected(`It answers with HTTP ${response.status}.`);
  return response.json();
}

const verdict = (issue, details) => ({ issue, status: details.length ? "problem" : "ok", details });

const jsonCheck = (issue, url, judge) => ({
  issues: [issue],
  run: async () => [verdict(issue, judge(await askJson(url)))],
});

/** During a live session OpenF1 may keep its free access closed; that is not a fault. */
export function closedForLiveSession(status, text) {
  return status === 401 && /live .*session/i.test(text);
}

async function checkOpenF1() {
  const response = await ask(OPENF1_URL + LAP_QUERY);
  if (!response.ok) {
    if (closedForLiveSession(response.status, await response.text()))
      return [{ issue: "openf1", status: "unknown", details: ["Closed during a live session."] }];
    throw new Unexpected(`It answers with HTTP ${response.status}.`);
  }
  return [verdict("openf1", judgeLap(await response.json()))];
}

/** Like the updater in the app: the first address that has something. */
export async function firstFeed(urls, get = ask) {
  for (const url of urls.slice(0, -1)) if ((await get(url, { method: "HEAD" })).ok) return url;
  return urls.at(-1);
}

/** The checksums of the release at `folder`, an address that ends with a slash. */
export async function checkChecksums({ folder, feed, pubkey }, get = ask) {
  const download = async (name) => {
    const answer = await get(folder + name, { seconds: DOWNLOAD_TIMEOUT_S });
    if (!answer.ok) throw new Unexpected(`${name} cannot be downloaded (HTTP ${answer.status}).`);
    return Buffer.from(await answer.arrayBuffer());
  };
  const list = String(await download(CHECKSUMS));
  const signature = String(await download(CHECKSUMS_SIGNATURE));
  const needed = [FIXED_DMG, updateUrl(feed)?.split("/").pop(), "latest.json", SBOM].filter(Boolean);
  const problems = judgeChecksums({ list, signature, pubkey, version: feed.version, needed });
  // An unsigned list says nothing about the files.
  return problems.length ? problems : wrongFiles(parseChecksums(list), download);
}

async function checkDownload() {
  const { endpoints, pubkey } = readJson("src-tauri/tauri.conf.json").plugins.updater;
  const feedUrl = await firstFeed(endpoints);
  const redirect = await ask(feedUrl, { method: "HEAD", redirect: "manual" });
  const feed = await askJson(feedUrl);
  const problems = judgeFeed(feed, tagFromRedirect(redirect.headers.get("location")));
  const files = [
    ["The .dmg", feedUrl.replace(/[^/]+$/, FIXED_DMG)],
    ["The update", updateUrl(feed)],
  ];
  for (const [name, url] of files.filter(([, url]) => url)) {
    const answer = await ask(url, { method: "HEAD" });
    const bytes = answer.headers.get("content-length");
    problems.push(...judgeDownload(name, answer.status, bytes === null ? null : Number(bytes)));
  }
  // Versions from before the checksums existed do not name them.
  if (problems.length === 0 && feed.checksums) problems.push(...(await checkChecksums({ folder: feedUrl.replace(/[^/]+$/, ""), feed, pubkey })));
  return [verdict("download", problems)];
}

export function judgeMultiViewer(release, known) {
  if (!parseVersion(release?.version))
    return [verdict("versions", ["No valid version in the answer."]), { issue: "multiviewer", status: "unknown", details: [] }];
  const newer = isNewer(release.version, known.version);
  return [
    verdict("versions", []),
    {
      issue: "multiviewer",
      status: newer ? "new" : "ok",
      details: newer ? [`MultiViewer ${release.version} is out. Companion was last tried with ${known.version}, on ${known.checked}.`] : [],
    },
  ];
}

async function checkLinks() {
  const files = ["", "docs/", "tools/"].flatMap((dir) => readdirSync(new URL(dir, ROOT)).filter((f) => f.endsWith(".md")).map((f) => dir + f));
  const found = new Map();
  for (const file of files) for (const link of linksIn(readFileSync(new URL(file, ROOT), "utf8"))) if (!found.has(link)) found.set(link, file);
  const gone = await Promise.all(
    [...found].map(async ([link, file]) => {
      const answer = await ask(link).then(
        (r) => (r.body?.cancel(), { status: r.status }),
        (e) => ({ code: e?.cause?.code }),
      );
      return isGone(answer) ? [`${link} in \`${file}\``] : [];
    }),
  );
  return [verdict("links", gone.flat())];
}

const LINKS = { issues: ["links"], run: checkLinks };

const CHECKS = [
  { issues: ["openf1"], run: checkOpenF1 },
  jsonCheck("f1tv", F1TV_URL, judgeF1tv),
  jsonCheck("circuits", CIRCUITS_URL + CIRCUIT, judgeCircuit),
  jsonCheck("radar", MANIFEST_URL, (body) => judgeRadar(body, Date.now())),
  jsonCheck("rainviewer", RAINVIEWER_URL, (body) => judgeRainViewer(body, Date.now())),
  jsonCheck("forecast", outlookUrl(FORECAST_CIRCUIT), (body) => judgeOutlook(body, FORECAST_CIRCUIT.forecast.model)),
  jsonCheck("map", MAP_STYLE_URL, judgeMapStyle),
  { issues: ["download"], run: checkDownload },
  {
    issues: ["versions", "multiviewer"],
    run: async () => judgeMultiViewer(await askJson(MULTIVIEWER_URL), readJson("tools/data/multiviewer-version.json")),
  },
  { issues: ["season"], run: async () => judgeSeason(new Date(), readJson("tools/data/season.json")) },
];

/** What went wrong in our own words, never in those of the service. */
export function explain(error) {
  if (error instanceof Unexpected) return error.message;
  if (error?.name === "TimeoutError") return `No answer within ${TIMEOUT_S} seconds.`;
  if (error instanceof SyntaxError) return "The answer is not valid JSON.";
  const code = error?.cause?.code;
  return /^[A-Z][A-Z0-9_]+$/.test(code ?? "") ? `No connection (${code}).` : "No connection.";
}

/** One try. A check that breaks off counts as a problem of its first issue; the rest is unknown. */
export async function attempt(check) {
  try {
    return await check.run();
  } catch (error) {
    return check.issues.map((issue, i) =>
      i === 0 ? { issue, status: "problem", details: [explain(error)] } : { issue, status: "unknown", details: [] },
    );
  }
}

const failed = (results) => results.some((r) => r.status === "problem");

/**
 * Every check, and once more after a pause for what failed: first shortly, then after `secondTryMs`.
 * @param {any[]} checks
 * @param {{ secondTryMs?: number, wait?: (ms: number) => Promise<unknown> }} options
 */
export async function runChecks(checks, { secondTryMs = 0, wait = sleep } = {}) {
  const twice = async (check) => {
    const first = await attempt(check);
    if (!failed(first)) return first;
    await wait(RETRY_AFTER_MS);
    return attempt(check);
  };
  const results = await Promise.all(checks.map(twice));
  if (secondTryMs > 0 && results.some(failed)) {
    await wait(secondTryMs);
    await Promise.all(
      checks.map(async (check, i) => {
        if (failed(results[i])) results[i] = await twice(check);
      }),
    );
  }
  return results.flat();
}

// ---- Telling ----

const WORDS = { ok: "Good", problem: "**Problem**", new: "**To do**", unknown: "Not checked" };

export function summary(results) {
  const rows = results.map((r) => `| ${ISSUES[r.issue].name} | ${WORDS[r.status]} | ${r.details.join(" ")} |`);
  return ["## Health check", "", "| What | Result | Details |", "| --- | --- | --- |", ...rows, ""].join("\n");
}

const needsIssue = (r) => r.status === "problem" || r.status === "new";

export function issueBody(result) {
  const closing = result.status === "new" ? "This issue closes by itself after that." : "This issue closes by itself when the check is good again.";
  return [...result.details.map((d) => `- ${d}`), "", ISSUES[result.issue].text, "", `_Opened by the daily check (\`tools/health-check.mjs\`). ${closing}_`].join("\n");
}

/** Which issues to open and close. `open`: the open issues with our label. Unknown changes nothing. */
export function issueChanges(results, open) {
  const withTitle = (r) => open.filter((i) => i.title === ISSUES[r.issue].title);
  return {
    toOpen: results.filter((r) => needsIssue(r) && withTitle(r).length === 0),
    toClose: results.filter((r) => r.status === "ok").flatMap(withTitle).map((i) => i.number),
  };
}

function gh(args, input) {
  return execFileSync("gh", args, { encoding: "utf8", input, stdio: ["pipe", "pipe", "inherit"] });
}

export function updateIssues(results, run = gh) {
  const open = JSON.parse(run(["issue", "list", "--label", LABEL, "--state", "open", "--limit", "100", "--json", "number,title"]));
  const { toOpen, toClose } = issueChanges(results, open);
  // `--force` also accepts a label that is already there.
  if (toOpen.length) run(["label", "create", LABEL, "--force", "--color", "D93F0B", "--description", "Found by the daily check"]);
  for (const result of toOpen)
    run(["issue", "create", "--title", ISSUES[result.issue].title, "--label", LABEL, "--body-file", "-"], issueBody(result));
  for (const number of toClose) run(["issue", "close", String(number), "--comment", "The daily check is good again."]);
}

async function main(args) {
  const at = args.indexOf("--second-try");
  const minutes = at < 0 ? 0 : Number(args[at + 1]);
  if (!isNumber(minutes)) throw new Error("--second-try needs a number of minutes");
  const withLinks = args.includes("--links") || new Date().getUTCDate() === 1;
  const results = await runChecks(withLinks ? [...CHECKS, LINKS] : CHECKS, { secondTryMs: minutes * 60_000 });
  const text = summary(results);
  console.log(text);
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, text);
  if (args.includes("--issues")) updateIssues(results);
  else if (results.some(needsIssue)) process.exitCode = 1;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await main(process.argv.slice(2));
