// @ts-nocheck: a plain JavaScript build tool, run by Node; Node type definitions are not installed.
// `npm run release`: publishes a new version on Codeberg, so people can download
// the .dmg and the app's update check finds it. Run it on the Mac, on main.
//
// What it does:
//  1. checks that main is clean and up to date, and that the signing key is there;
//  2. builds the app as version 0.1.<build> with the update files (tools/build.mjs);
//  3. pushes main and the tag v0.1.<build> to Codeberg;
//  4. makes a release with the .dmg and the update archive (.app.tar.gz);
//  5. replaces latest.json in the release "updater": the file the app checks.
//
// `npm run release -- --dry-run` does steps 1 and 2 and writes latest.json next to
// the build, without uploading anything. `--notes "text"` sets the release notes;
// without it they list the pull requests merged since the previous version.
//
// Secrets never live in the repository. On the Mac they are in:
//  - ~/.tauri/companion-for-multiviewer.key: the private update-signing key;
//  - the login keychain, item "companion-updater-key": the key's password;
//  - the login keychain, item "companion-codeberg-token": a Codeberg access token.
// `npm run release:setup` makes the first two and stores the token (once).
// Environment variables TAURI_SIGNING_PRIVATE_KEY(_PASSWORD) and CODEBERG_TOKEN win.

import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "./build.mjs";
import { appVersion, baseVersion, buildNumber, git } from "./version.mjs";

export const FORGE = "https://codeberg.org";
export const OWNER = "mveen";
export const REPO = "Companion-for-MultiViewer";
/** The release whose latest.json the app reads (see plugins.updater in tauri.conf.json). */
export const FEED_TAG = "updater";
export const PLATFORM = "darwin-aarch64";
export const KEY_PATH = join(homedir(), ".tauri", "companion-for-multiviewer.key");
export const KEYCHAIN_KEY_PASSWORD = "companion-updater-key";
export const KEYCHAIN_TOKEN = "companion-codeberg-token";

const ROOT = new URL("..", import.meta.url).pathname;
const TAURI_CONF = join(ROOT, "src-tauri", "tauri.conf.json");
const BUNDLE = join(ROOT, "src-tauri", "target", "release", "bundle");

// ---- Pure helpers (covered by src/lib/release.test.ts) ----

/** File names without spaces, so the download links stay readable. */
export function assetName(version, kind) {
  const ext = { dmg: "dmg", update: "app.tar.gz" }[kind];
  return `Companion-for-MultiViewer_${version}_aarch64.${ext}`;
}

/** Where a file of a release can be downloaded. */
export function downloadUrl(tag, name, forge = FORGE, owner = OWNER, repo = REPO) {
  return `${forge}/${owner}/${repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(name)}`;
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
    `Download **${assetName(version, "dmg")}** (Mac with Apple Silicon), open it and drag`,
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

function stop(message) {
  console.error(`\n✖ ${message}\n`);
  process.exit(1);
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
  if (git("status", "--porcelain") !== "") stop("There are uncommitted changes. Commit or remove them first.");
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

function codebergToken() {
  const token = process.env.CODEBERG_TOKEN || keychain(KEYCHAIN_TOKEN);
  if (!token) stop("No Codeberg token. Run: npm run release:setup");
  return token;
}

/** The newest file in a folder whose name ends with `suffix`. */
function newest(dir, suffix) {
  if (!existsSync(dir)) return null;
  const hits = readdirSync(dir).filter((f) => f.endsWith(suffix));
  return hits.length ? join(dir, hits.sort().pop()) : null;
}

async function api(token, method, path, body) {
  const response = await fetch(`${FORGE}/api/v1/repos/${OWNER}/${REPO}${path}`, {
    method,
    headers: { Authorization: `token ${token}`, ...(body && !(body instanceof FormData) ? { "Content-Type": "application/json" } : {}) },
    body: body instanceof FormData ? body : body ? JSON.stringify(body) : undefined,
  });
  if (response.status === 404 && method === "GET") return null;
  if (!response.ok) stop(`Codeberg said ${response.status} to ${method} ${path}: ${await response.text()}`);
  return response.status === 204 ? null : response.json();
}

async function upload(token, releaseId, file, name) {
  const form = new FormData();
  form.append("attachment", new Blob([readFileSync(file)]), name);
  console.log(`  uploading ${name}`);
  return api(token, "POST", `/releases/${releaseId}/assets?name=${encodeURIComponent(name)}`, form);
}

function lastVersionTag() {
  return git("describe", "--tags", "--abbrev=0", "--match", "v*", "HEAD^") || "";
}

async function main() {
  const args = process.argv.slice(2);
  const dryRun = args.includes("--dry-run");
  const notesAt = args.indexOf("--notes");
  checkRepository();
  const { key, password } = signingKey();
  const token = dryRun ? "" : codebergToken();

  const version = appVersion(baseVersion(), buildNumber());
  const tag = `v${version}`;
  if (!dryRun && (await api(token, "GET", `/releases/tags/${tag}`))) stop(`Version ${version} is already published.`);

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

  console.log("\nPushing main and the tag to Codeberg");
  const remote = `${FORGE}/${OWNER}/${REPO}.git`;
  // Basic authentication with the token as password: what git over HTTPS expects.
  const basic = Buffer.from(`${OWNER}:${token}`).toString("base64");
  const auth = `http.extraHeader=Authorization: Basic ${basic}`;
  git("tag", "-f", tag);
  execFileSync("git", ["-c", auth, "push", remote, "main", `refs/tags/${tag}`], { stdio: "inherit" });

  console.log("Making the release");
  const release = await api(token, "POST", "/releases", {
    tag_name: tag,
    name: `Companion for MultiViewer ${version}`,
    body: releaseBody(version, notes),
  });
  await upload(token, release.id, dmg, assetName(version, "dmg"));
  await upload(token, release.id, archive, assetName(version, "update"));

  console.log("Updating the update feed");
  let feedRelease = await api(token, "GET", `/releases/tags/${FEED_TAG}`);
  if (!feedRelease) {
    feedRelease = await api(token, "POST", "/releases", {
      tag_name: FEED_TAG,
      target_commitish: "main",
      name: "Update feed (used by the app, do not delete)",
      body: "latest.json in this release tells the app which version is the newest.",
      // A pre-release, so the newest real version stays "latest" on the release page.
      prerelease: true,
    });
  }
  for (const asset of feedRelease.assets ?? []) {
    if (asset.name === "latest.json") await api(token, "DELETE", `/releases/${feedRelease.id}/assets/${asset.id}`);
  }
  await upload(token, feedRelease.id, feedFile, "latest.json");

  console.log(`\n✔ Published ${version}: ${FORGE}/${OWNER}/${REPO}/releases/tag/${tag}\n`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  await main();
}
