// @ts-nocheck: a plain JavaScript build tool, run by Node; Node type definitions are not installed.
// `npm run release`: publishes a new version on GitHub, next to the source code, so people
// can download the .dmg and the app's update check finds it. Run it on the Mac, on main.
//
// What it does:
//  1. checks that main is clean and up to date, and that the signing key is there;
//  2. builds the app as version 0.1.<build> with the update files (tools/build.mjs);
//  3. makes a release v0.1.<build> with the .dmg, the update archive (.app.tar.gz) and
//     latest.json: the file the app checks, always read from the newest release;
//  4. does the same in mveen/companion-for-multiviewer-releases, where the downloads used to
//     be and older installed apps still look. That stops by itself once it is archived.
//
// `npm run release -- --dry-run` does steps 1 and 2 and writes latest.json next to
// the build, without uploading anything. `--notes "text"` sets the release notes;
// without them they list the pull requests merged since the previous version.
//
// Secrets never live in the repository. On the Mac they are in:
//  - ~/.tauri/companion-for-multiviewer.key: the private update-signing key;
//  - the login keychain, item "companion-updater-key": the key's password;
// Uploading goes through the GitHub CLI (`gh`), signed in as the owner, like the
// Fitframe releases. `npm run release:setup` makes the key (once).
// Environment variables TAURI_SIGNING_PRIVATE_KEY(_PASSWORD) win.

import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "./build.mjs";
import { appVersion, baseVersion, buildNumber, git } from "./version.mjs";

export const FORGE = "https://github.com";
export const OWNER = "mveen";
export const REPO = "Companion-for-MultiViewer";
/** Where the downloads were until December 2026. Apps installed before then only look there. */
export const OLD_REPO = "companion-for-multiviewer-releases";
export const PLATFORM = "darwin-aarch64";
export const KEY_PATH = join(homedir(), ".tauri", "companion-for-multiviewer.key");
export const KEYCHAIN_KEY_PASSWORD = "companion-updater-key";

const ROOT = new URL("..", import.meta.url).pathname;
const TAURI_CONF = join(ROOT, "src-tauri", "tauri.conf.json");
const BUNDLE = join(ROOT, "src-tauri", "target", "release", "bundle");

// ---- Pure helpers (covered by src/lib/release.test.ts) ----

/** The .dmg once more under a fixed name, so one download link always gives the newest. */
export const FIXED_DMG = "Companion-for-MultiViewer.dmg";

/** File names without spaces, so the download links stay readable. */
export function assetName(version, kind) {
  const ext = { dmg: "dmg", update: "app.tar.gz" }[kind];
  return `Companion-for-MultiViewer_${version}_aarch64.${ext}`;
}

/** Where the app reads latest.json: always from the newest release. */
export function feedUrl(forge = FORGE, owner = OWNER, repo = REPO) {
  return `${forge}/${owner}/${repo}/releases/latest/download/latest.json`;
}

/** Where a file of a release can be downloaded. */
export function downloadUrl(tag, name, forge = FORGE, owner = OWNER, repo = REPO) {
  return `${forge}/${owner}/${repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(name)}`;
}

/** Link that always downloads the newest .dmg. */
export function fixedDmgUrl(forge = FORGE, owner = OWNER, repo = REPO) {
  return `${forge}/${owner}/${repo}/releases/latest/download/${FIXED_DMG}`;
}

/** The file the app's update check reads (format of Tauri's updater). */
export function latestJson({ version, notes, date, url, signature }) {
  return {
    version,
    notes,
    pub_date: date.toISOString().replace(/\.\d{3}Z$/, "Z"),
    platforms: { [PLATFORM]: { url, signature: signature.trim() } },
  };
}

/**
 * Release notes from the merge commits since the previous version: the title of
 * each pull request, as a list. `titleOf(n)` gives the pull request's current
 * title on GitHub (so a title fixed after merging, e.g. translated into English,
 * is used); without it, or when it gives nothing, the title as it was at the
 * merge (the line after "Merge pull request #n from …").
 * @param {string} log
 * @param {(n: number) => string | null} [titleOf]
 */
export function notesFromMerges(log, titleOf = (_n) => null) {
  const titles = [];
  for (const entry of log.split("\u0000")) {
    const lines = entry.split("\n").map((l) => l.trim()).filter(Boolean);
    if (lines.length === 0) continue;
    const merge = /^Merge pull request #(\d+)/.exec(lines[0]);
    // Package updates by Dependabot are no news for users.
    if (merge && /^Merge pull request #\d+ from \S+\/dependabot\//.test(lines[0])) continue;
    if (merge) titles.push(`${titleOf(Number(merge[1])) || lines[1] || lines[0]} (#${merge[1]})`);
    else if (!/^Merge /.test(lines[0])) titles.push(lines[0]);
  }
  return titles.map((t) => `- ${t}`).join("\n");
}

/** The text on the release page: what is new, and how to install for the first time. */
export function releaseBody(version, notes) {
  const build = version.split(".").pop();
  return [
    `Build ${build}.`,
    "",
    notes ? `## What's new\n\n${notes}` : "",
    "",
    "## Install",
    "",
    `Download **${FIXED_DMG}** (Mac with Apple Silicon; the same file as ${assetName(version, "dmg")}), open it and drag`,
    "**Companion for MultiViewer** to **Applications**.",
    "",
    "The app is not signed with a paid Apple developer account. The first time you open it,",
    "macOS says it cannot check it. Close that message with **Done**, go to **System Settings >",
    "Privacy & Security**, scroll down and click **Open Anyway**. After that it opens normally,",
    "and later versions install from within the app.",
    "",
    "The `.app.tar.gz` file is for the app's own update check; you do not need it.",
  ]
    .join("\n")
    .replace(/\n{3,}/g, "\n\n");
}

// ---- Steps on the Mac ----

class Stop extends Error {}

/** Ends the release with a message; main() prints it and exits. */
function stop(message) {
  throw new Stop(message);
}

/**
 * Runs the GitHub CLI and returns what it prints; tests swap in a fake one.
 * `allowFail`: return null instead of stopping when gh reports an error.
 */
let gh = (args, { allowFail = false } = {}) => {
  try {
    return String(execFileSync("gh", args, { stdio: ["ignore", "pipe", "pipe"], maxBuffer: 16 * 1024 * 1024 }));
  } catch (e) {
    if (allowFail) return null;
    const why = String(e.stderr ?? "").trim() || e.message;
    return stop(`gh ${args.slice(0, 2).join(" ")} failed: ${why}`);
  }
};
export function setGh(fn) {
  gh = fn;
}

const SLUG = `${OWNER}/${REPO}`;

/** A pull request's current title on GitHub, or null when gh cannot get it. */
export function prTitle(number) {
  const title = gh(["api", `repos/${SLUG}/pulls/${number}`, "--jq", ".title"], { allowFail: true });
  return title ? title.trim() || null : null;
}

/** A secret from the macOS keychain, or "" when it is not there. */
export function keychain(service) {
  try {
    return String(
      execFileSync("security", ["find-generic-password", "-a", process.env.USER ?? "", "-s", service, "-w"], {
        stdio: ["ignore", "pipe", "ignore"],
      }),
    ).trim();
  } catch {
    return "";
  }
}

function checkRepository() {
  if (git("rev-parse", "--abbrev-ref", "HEAD") !== "main") stop("Switch to main first: git checkout main");
  // Untracked files (such as recordings) do not end up in the app; changed files would.
  if (git("status", "--porcelain", "--untracked-files=no") !== "") stop("There are uncommitted changes. Commit or undo them first.");
  git("fetch", "origin", "main");
  if (git("rev-parse", "HEAD") !== git("rev-parse", "origin/main")) stop("main is not the same as GitHub. Run: git pull");
  if (buildNumber() === null) stop("The git history is incomplete. Run: git fetch --unshallow");
}

function signingKey() {
  const fromEnv = process.env.TAURI_SIGNING_PRIVATE_KEY;
  const key = fromEnv || (existsSync(KEY_PATH) ? readFileSync(KEY_PATH, "utf8").trim() : "");
  if (!key) stop(`No update-signing key at ${KEY_PATH}. Run: npm run release:setup`);
  const password = process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? keychain(KEYCHAIN_KEY_PASSWORD);
  // The public key in the app must belong to this private key, or no update would ever install.
  const pub = existsSync(`${KEY_PATH}.pub`) ? readFileSync(`${KEY_PATH}.pub`, "utf8").trim() : "";
  const built = JSON.parse(readFileSync(TAURI_CONF, "utf8")).plugins.updater.pubkey.trim();
  if (!fromEnv && pub !== built) {
    stop("The public key in src-tauri/tauri.conf.json does not match ~/.tauri/companion-for-multiviewer.key.pub.");
  }
  return { key, password };
}

function checkGitHub() {
  if (gh(["auth", "status"], { allowFail: true }) === null) {
    stop("The GitHub CLI is not installed or not signed in. Run: brew install gh && gh auth login");
  }
}

/** The newest file in a folder whose name ends with `suffix`. */
function newest(dir, suffix) {
  if (!existsSync(dir)) return null;
  const hits = readdirSync(dir).filter((f) => f.endsWith(suffix));
  return hits.length ? join(dir, hits.sort().pop()) : null;
}

/**
 * The repositories that get this version: this one, and the old one until it is archived.
 * Stops when this one is private: nobody could download from it.
 */
export function targets() {
  const state = (repo) => JSON.parse(gh(["api", `repos/${OWNER}/${repo}`]));
  if (state(REPO).private) stop(`${SLUG} is still private, so nobody could download this version. Make it public first.`);
  return state(OLD_REPO).archived ? [REPO] : [REPO, OLD_REPO];
}

/** The tag of the previous published version, or "" for the first. */
function lastVersionTag() {
  return git("describe", "--tags", "--abbrev=0", "--match", "v*", "HEAD^") || "";
}

/** Releases of a repository, drafts included. */
function releases(repo) {
  return JSON.parse(gh(["api", `repos/${OWNER}/${repo}/releases?per_page=100`]) || "[]");
}

/** Whether this version is already out (a draft left by a failed run does not count). */
export function isPublished(tag, repo = REPO) {
  return releases(repo).some((r) => r.tag_name === tag && !r.draft);
}

/**
 * Makes the release with its files. It stays a draft until every file is there,
 * so the app's update check (which reads the newest release) never sees half of one.
 * `commit`: what the tag points at; only for the repository that has the source code.
 */
export function publishRelease({ repo = REPO, commit = "", version, tag, notes, dmg, archive, feedFile }) {
  const slug = `${OWNER}/${repo}`;
  // A draft left behind by an earlier run that failed halfway is replaced.
  for (const r of releases(repo)) {
    if (r.draft && r.tag_name === tag) gh(["api", "-X", "DELETE", `repos/${slug}/releases/${r.id}`]);
  }
  // gh names each file after the file itself, so the files go to a folder under their final names.
  const dir = mkdtempSync(join(tmpdir(), "companion-release-"));
  try {
    const files = [
      [dmg, assetName(version, "dmg")],
      [dmg, FIXED_DMG],
      [archive, assetName(version, "update")],
      [feedFile, "latest.json"],
    ].map(([from, name]) => {
      copyFileSync(from, join(dir, name));
      return join(dir, name);
    });
    const notesFile = join(dir, "notes.md");
    writeFileSync(notesFile, releaseBody(version, notes));
    console.log(`\nUploading the release to ${slug}`);
    gh(["release", "create", tag, ...files, "--repo", slug, "--title", `Companion for MultiViewer ${version}`,
      "--notes-file", notesFile, "--draft", ...(commit ? ["--target", commit] : [])]);
    gh(["release", "edit", tag, "--repo", slug, "--draft=false", "--latest"]);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

async function main() {
  const args = process.argv.slice(2);
  const dryRun = args.includes("--dry-run");
  const notesAt = args.indexOf("--notes");
  checkRepository();
  const { key, password } = signingKey();
  if (!dryRun) checkGitHub();

  const version = appVersion(baseVersion(), buildNumber());
  const tag = `v${version}`;
  // After an upload that failed halfway, only the repository that misses this version gets it.
  const missing = dryRun ? [REPO] : targets().filter((repo) => !isPublished(tag, repo));
  if (missing.length === 0) stop(`Version ${version} is already published.`);

  process.env.TAURI_SIGNING_PRIVATE_KEY = key;
  process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD = password;
  build({ bundle: { createUpdaterArtifacts: true } });

  const dmg = newest(join(BUNDLE, "dmg"), `_${version}_aarch64.dmg`);
  const archive = newest(join(BUNDLE, "macos"), ".app.tar.gz");
  if (!dmg || !archive || !existsSync(`${archive}.sig`)) stop("The build did not make the .dmg, .app.tar.gz and .sig files.");

  const since = lastVersionTag();
  const log = since ? git("log", "--first-parent", "-z", "--format=%B", `${since}..HEAD`) : "";
  const notes =
    notesAt >= 0 ? String(args[notesAt + 1] ?? "") : since ? notesFromMerges(log, prTitle) : "First published version.";
  const feedFile = join(BUNDLE, "latest.json");
  // Each repository refers to its own files: a signature only fits the build it was made for.
  const writeFeed = (repo) => {
    const feed = latestJson({
      version,
      notes,
      date: new Date(),
      url: downloadUrl(tag, assetName(version, "update"), FORGE, OWNER, repo),
      signature: readFileSync(`${archive}.sig`, "utf8"),
    });
    writeFileSync(feedFile, `${JSON.stringify(feed, null, 2)}\n`);
  };
  writeFeed(missing[0]);
  console.log(`\nBuilt ${basename(dmg)}\nUpdate feed: ${feedFile}`);
  if (dryRun) {
    console.log("Dry run: nothing uploaded.");
    return;
  }

  const commit = git("rev-parse", "HEAD");
  for (const repo of missing) {
    writeFeed(repo);
    publishRelease({ repo, commit: repo === REPO ? commit : "", version, tag, notes, dmg, archive, feedFile });
  }
  git("tag", "-f", tag);
  console.log(`\n✔ Published ${version}: ${FORGE}/${OWNER}/${REPO}/releases/tag/${tag}\n`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  try {
    await main();
  } catch (e) {
    console.error(`\n✖ ${e instanceof Stop ? e.message : e?.stack ?? e}\n`);
    process.exit(1);
  }
}
