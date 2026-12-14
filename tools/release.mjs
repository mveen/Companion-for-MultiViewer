// @ts-nocheck: a plain JavaScript build tool, run by Node; Node type definitions are not installed.
// `npm run release`: publishes a new version in the public repository
// mveen/companion-for-multiviewer-releases, so people can download the .dmg and
// the app's update check finds it. The source code stays private. Run it on the
// Mac, on main.
//
// What it does:
//  1. checks that main is clean and up to date, and that the signing key is there;
//  2. builds the app as version 0.1.<build> with the update files (tools/build.mjs);
//  3. makes the public repository if it is not there yet;
//  4. makes a release v0.1.<build> there with the .dmg, the update archive
//     (.app.tar.gz) and latest.json: the file the app checks, always read from
//     the newest release.
//
// `npm run release -- --dry-run` does steps 1 and 2 and writes latest.json next to
// the build, without uploading anything. `--notes "text"` sets the release notes;
// without them they list the pull requests merged since the previous version.
//
// Secrets never live in the repository. On the Mac they are in:
//  - ~/.tauri/companion-for-multiviewer.key: the private update-signing key;
//  - the login keychain, item "companion-updater-key": the key's password;
//  - a GitHub token: from the GitHub CLI (`gh auth token`) when it is installed,
//    otherwise the login keychain, item "companion-github-token".
// `npm run release:setup` makes the key and stores the token (once).
// Environment variables TAURI_SIGNING_PRIVATE_KEY(_PASSWORD) and GITHUB_TOKEN win.

import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "./build.mjs";
import { appVersion, baseVersion, buildNumber, git } from "./version.mjs";

export const FORGE = "https://github.com";
export const API = "https://api.github.com";
export const OWNER = "mveen";
/** Public repository with only the downloads; the source code stays private. */
export const REPO = "companion-for-multiviewer-releases";
export const PLATFORM = "darwin-aarch64";
export const KEY_PATH = join(homedir(), ".tauri", "companion-for-multiviewer.key");
export const KEYCHAIN_KEY_PASSWORD = "companion-updater-key";
export const KEYCHAIN_TOKEN = "companion-github-token";

const ROOT = new URL("..", import.meta.url).pathname;
const TAURI_CONF = join(ROOT, "src-tauri", "tauri.conf.json");
const BUNDLE = join(ROOT, "src-tauri", "target", "release", "bundle");

// ---- Pure helpers (covered by src/lib/release.test.ts) ----

/** File names without spaces, so the download links stay readable. */
/** The .dmg once more under a fixed name, so one download link always gives the newest. */
export const FIXED_DMG = "Companion-for-MultiViewer.dmg";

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

/** The file the app's update check reads (format of Tauri's updater). */
/** Link that always downloads the newest .dmg. */
export function fixedDmgUrl(forge = FORGE, owner = OWNER, repo = REPO) {
  return `${forge}/${owner}/${repo}/releases/latest/download/${FIXED_DMG}`;
}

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
 * each pull request (the line after "Merge pull request #n from …"), as a list.
 */
export function notesFromMerges(log) {
  const titles = [];
  for (const entry of log.split("\u0000")) {
    const lines = entry.split("\n").map((l) => l.trim()).filter(Boolean);
    if (lines.length === 0) continue;
    const merge = /^Merge pull request #(\d+)/.exec(lines[0]);
    if (merge) titles.push(`${lines[1] ?? lines[0]} (#${merge[1]})`);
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

/** The HTTP client; tests swap in a fake one. */
let http = (url, init) => fetch(url, init);
export function setHttp(fn) {
  http = fn;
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

function githubToken() {
  let token = process.env.GITHUB_TOKEN || "";
  if (!token) {
    try {
      token = String(execFileSync("gh", ["auth", "token"], { stdio: ["ignore", "pipe", "ignore"] })).trim();
    } catch {
      token = keychain(KEYCHAIN_TOKEN);
    }
  }
  if (!token) stop("No GitHub token. Run: npm run release:setup");
  return token;
}

/** The newest file in a folder whose name ends with `suffix`. */
function newest(dir, suffix) {
  if (!existsSync(dir)) return null;
  const hits = readdirSync(dir).filter((f) => f.endsWith(suffix));
  return hits.length ? join(dir, hits.sort().pop()) : null;
}

async function github(token, method, url, body, contentType = "application/json") {
  const response = await http(url.startsWith("https://") ? url : `${API}${url}`, {
    method,
    headers: {
      Authorization: `Bearer ${token}`,
      Accept: "application/vnd.github+json",
      "X-GitHub-Api-Version": "2022-11-28",
      ...(body ? { "Content-Type": contentType } : {}),
    },
    body: body === undefined ? undefined : typeof body === "string" || body instanceof Uint8Array ? body : JSON.stringify(body),
  });
  if (response.status === 404 && method === "GET") return null;
  if (!response.ok) stop(`GitHub said ${response.status} to ${method} ${url}: ${await response.text()}`);
  return response.status === 204 ? null : response.json();
}

export async function upload(token, release, file, name, contentType) {
  console.log(`  uploading ${name}`);
  const url = `https://uploads.github.com/repos/${OWNER}/${REPO}/releases/${release.id}/assets?name=${encodeURIComponent(name)}`;
  return github(token, "POST", url, new Uint8Array(readFileSync(file)), contentType);
}

/** Makes the public downloads repository the first time. */
export async function ensureRepository(token) {
  if (await github(token, "GET", `/repos/${OWNER}/${REPO}`)) return;
  console.log(`Making the public repository ${OWNER}/${REPO}`);
  await github(token, "POST", "/user/repos", {
    name: REPO,
    description: "Downloads of Companion for MultiViewer (Mac, Apple Silicon)",
    private: false,
    has_issues: false,
    has_wiki: false,
    has_projects: false,
    // A first commit with a README, so releases have something to point at.
    auto_init: true,
  });
}

function lastVersionTag() {
  return git("describe", "--tags", "--abbrev=0", "--match", "v*", "HEAD^") || "";
}

/**
 * Makes the release with its files. It stays a draft until every file is there,
 * so the app's update check (which reads the newest release) never sees half of one.
 */
export async function publishRelease(token, { version, tag, notes, dmg, archive, feedFile }) {
  console.log("\nMaking the release");
  const release = await github(token, "POST", `/repos/${OWNER}/${REPO}/releases`, {
    tag_name: tag,
    name: `Companion for MultiViewer ${version}`,
    body: releaseBody(version, notes),
    // Not "latest" until every file is there, so the app never sees half a release.
    draft: true,
  });
  await upload(token, release, dmg, assetName(version, "dmg"), "application/x-apple-diskimage");
  await upload(token, release, dmg, FIXED_DMG, "application/x-apple-diskimage");
  await upload(token, release, archive, assetName(version, "update"), "application/gzip");
  await upload(token, release, feedFile, "latest.json", "application/json");
  await github(token, "PATCH", `/repos/${OWNER}/${REPO}/releases/${release.id}`, { draft: false, make_latest: "true" });
}

async function main() {
  const args = process.argv.slice(2);
  const dryRun = args.includes("--dry-run");
  const notesAt = args.indexOf("--notes");
  checkRepository();
  const { key, password } = signingKey();
  const token = dryRun ? "" : githubToken();

  const version = appVersion(baseVersion(), buildNumber());
  const tag = `v${version}`;
  if (!dryRun) {
    await ensureRepository(token);
    if (await github(token, "GET", `/repos/${OWNER}/${REPO}/releases/tags/${tag}`)) stop(`Version ${version} is already published.`);
  }

  process.env.TAURI_SIGNING_PRIVATE_KEY = key;
  process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD = password;
  build({ bundle: { createUpdaterArtifacts: true } });

  const dmg = newest(join(BUNDLE, "dmg"), `_${version}_aarch64.dmg`);
  const archive = newest(join(BUNDLE, "macos"), ".app.tar.gz");
  if (!dmg || !archive || !existsSync(`${archive}.sig`)) stop("The build did not make the .dmg, .app.tar.gz and .sig files.");

  const since = lastVersionTag();
  const log = since ? git("log", "--first-parent", "-z", "--format=%B", `${since}..HEAD`) : "";
  const notes =
    notesAt >= 0 ? String(args[notesAt + 1] ?? "") : since ? notesFromMerges(log) : "First published version.";
  const feed = latestJson({
    version,
    notes,
    date: new Date(),
    url: downloadUrl(tag, assetName(version, "update")),
    signature: readFileSync(`${archive}.sig`, "utf8"),
  });
  const feedFile = join(BUNDLE, "latest.json");
  writeFileSync(feedFile, `${JSON.stringify(feed, null, 2)}\n`);
  console.log(`\nBuilt ${basename(dmg)}\nUpdate feed: ${feedFile}`);
  if (dryRun) {
    console.log("Dry run: nothing uploaded.");
    return;
  }

  await publishRelease(token, { version, tag, notes, dmg, archive, feedFile });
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
