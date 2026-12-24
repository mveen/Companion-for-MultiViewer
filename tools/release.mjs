// `npm run release`: publishes a new version on GitHub, next to the source code, so people
// can download the .dmg and the app's update check finds it. Run it on the Mac, on main.
//
// What it does:
//  1. checks that main is clean and up to date, and that the signing key is there;
//  2. builds the app as version 0.1.<build> with the update files (tools/build.mjs);
//  3. makes a release v0.1.<build> with the .dmg, the update archive (.app.tar.gz),
//     latest.json (the file the app checks, always read from the newest release), the list
//     of all packages and the signed checksums of all these files;
//  4. does the same in mveen/companion-for-multiviewer-releases, where the downloads used to
//     be and older installed apps still look. That stops by itself once it is archived.
//
// `npm run release -- --dry-run` does steps 1 and 2 and puts all files of the release in
// one folder, without uploading anything. `--checked` skips the question whether the checks by hand
// in docs/testing.md were done. `--notes "text"` sets the release notes;
// without them they list the pull requests merged since the previous version.
//
// Secrets never live in the repository. On the Mac they are in:
//  - ~/.tauri/companion-for-multiviewer.key: the private update-signing key;
//  - the login keychain, item "companion-updater-key": the key's password;
// Uploading goes through the GitHub CLI (`gh`), signed in as the owner, like the
// Fitframe releases. `npm run release:setup` makes the key (once).
// Environment variables TAURI_SIGNING_PRIVATE_KEY(_PASSWORD) win.

import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { createInterface } from "node:readline/promises";
import { fileURLToPath } from "node:url";
import { build } from "./build.mjs";
import { CHECKSUMS, CHECKSUMS_SIGNATURE, checkSignature, checksumList, fromTauri, minisignKey, signedVersion } from "./checksums.mjs";
import { SBOM, sbom } from "./sbom.mjs";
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

/**
 * The file the app's update check reads (format of Tauri's updater). `checksums` is only for the
 * daily check: a version that names them must have them, older versions do not.
 */
export function latestJson({ version, notes, date, url, signature }) {
  return {
    version,
    notes,
    pub_date: date.toISOString().replace(/\.\d{3}Z$/, "Z"),
    platforms: { [PLATFORM]: { url, signature: signature.trim() } },
    checksums: CHECKSUMS,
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

const CHECK_GUIDE = `${FORGE}/${OWNER}/${REPO}/blob/main/SECURITY.md#check-a-download`;

/** The text on the release page: what is new, and how to install for the first time. */
export function releaseBody(version, notes) {
  const build = version.split(".").pop();
  const dmg = assetName(version, "dmg");
  return [
    `Build ${build}.`,
    "",
    notes ? `## What's new\n\n${notes}` : "",
    "",
    "## Install",
    "",
    `Download **${FIXED_DMG}** (Mac with Apple Silicon; the same file as ${dmg}), open it and drag`,
    "**Companion for MultiViewer** to **Applications**.",
    "",
    "The app is not signed with a paid Apple developer account. The first time you open it,",
    "macOS says it cannot check it. Close that message with **Done**, go to **System Settings >",
    "Privacy & Security**, scroll down and click **Open Anyway**. After that it opens normally,",
    "and later versions install from within the app.",
    "",
    "## The other files",
    "",
    "You do not need them. The `.app.tar.gz` file and `latest.json` are for the app's own update check.",
    `\`${CHECKSUMS}\` and its signature are there to [check your download](${CHECK_GUIDE}), and \`${SBOM}\``,
    "lists every open-source package in the app and the exact code it was built from.",
  ]
    .join("\n")
    .replace(/\n{3,}/g, "\n\n");
}

/** The numbered list under "By hand, on a Mac" in docs/testing.md, without Markdown. */
export function checksByHand(testing) {
  const section = testing.split("\n## By hand, on a Mac\n")[1]?.split("\n## ")[0] ?? "";
  return [...section.matchAll(/^\d+\. .+$/gm)].map((m) => m[0].replaceAll("**", ""));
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
 * @type {(args: string[], options?: { allowFail?: boolean }) => any}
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
  if (git("rev-parse", "--abbrev-ref", "HEAD") !== "main") stop("Switch to main first: npm run latest");
  // Untracked files (such as recordings) do not end up in the app; changed files would.
  if (git("status", "--porcelain", "--untracked-files=no") !== "") stop("There are uncommitted changes. Commit or undo them first.");
  git("fetch", "origin", "main");
  if (git("rev-parse", "HEAD") !== git("rev-parse", "origin/main")) stop("main is not the same as GitHub. Run: npm run latest");
  if (buildNumber() === null) stop("The git history is incomplete. Run: git fetch --unshallow");
}

/** The public key that is built into the app. */
function publicKey() {
  return JSON.parse(readFileSync(TAURI_CONF, "utf8")).plugins.updater.pubkey.trim();
}

function signingKey() {
  const fromEnv = process.env.TAURI_SIGNING_PRIVATE_KEY;
  const key = fromEnv || (existsSync(KEY_PATH) ? readFileSync(KEY_PATH, "utf8").trim() : "");
  if (!key) stop(`No update-signing key at ${KEY_PATH}. Run: npm run release:setup`);
  const password = process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? keychain(KEYCHAIN_KEY_PASSWORD);
  // The public key in the app must belong to this private key, or no update would ever install.
  const pub = existsSync(`${KEY_PATH}.pub`) ? readFileSync(`${KEY_PATH}.pub`, "utf8").trim() : "";
  const built = publicKey();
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

/** The commit in full, and what built it: for a rebuild to compare with (SECURITY.md). */
function writeSbom(version, commit, path) {
  const versionOf = (command) => String(execFileSync(command, ["--version"])).trim();
  const list = JSON.parse(readFileSync(join(ROOT, "build", "licences.json"), "utf8"));
  const tools = { rust: versionOf("rustc"), node: process.version };
  const bom = sbom({ list, version, commit, repository: `${FORGE}/${OWNER}/${REPO}`, date: new Date(), tools });
  writeFileSync(path, `${JSON.stringify(bom, null, 2)}\n`);
}

/**
 * Signs a file with the key for updates (from the environment, see main) and returns the
 * signature as minisign writes it. Stops when the app itself would not accept that signature.
 */
export function sign(path, version, pubkey = publicKey()) {
  const tauri = join(ROOT, "node_modules", ".bin", "tauri");
  try {
    execFileSync(tauri, ["signer", "sign", "--app-version", version, path], { stdio: ["ignore", "ignore", "pipe"] });
  } catch (e) {
    stop(`Signing ${basename(path)} failed: ${String(e.stderr ?? "").trim() || e.message}`);
  }
  const signature = fromTauri(readFileSync(`${path}.sig`, "utf8"));
  rmSync(`${path}.sig`);
  if (signedVersion(checkSignature(readFileSync(path), signature, pubkey)) !== version) {
    stop(`The signature of ${basename(path)} does not fit the public key ${minisignKey(pubkey)}.`);
  }
  return signature;
}

/** The newest file in a folder whose name ends with `suffix`. */
function newest(dir, suffix) {
  if (!existsSync(dir)) return null;
  const hits = readdirSync(dir).filter((f) => f.endsWith(suffix));
  const last = hits.sort().pop();
  return last ? join(dir, last) : null;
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

/** The tag of the previous version, or "" for the first. */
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
 * Puts all files of a release in a folder, under their final names, and returns their paths.
 * The checksums are made here, of exactly what is uploaded: latest.json differs per repository.
 * `signer` signs the list; tests swap in a fake one.
 */
export function collectFiles(dir, { version, dmg, archive, feedFile, sbomFile, signer = sign }) {
  const files = [
    [dmg, assetName(version, "dmg")],
    [dmg, FIXED_DMG],
    [archive, assetName(version, "update")],
    [feedFile, "latest.json"],
    [sbomFile, SBOM],
  ];
  for (const [from, name] of files) copyFileSync(from, join(dir, name));
  const names = files.map(([, name]) => name);
  const list = join(dir, CHECKSUMS);
  writeFileSync(list, checksumList(names.map((name) => [name, readFileSync(join(dir, name))])));
  writeFileSync(join(dir, CHECKSUMS_SIGNATURE), signer(list, version));
  return [...names, CHECKSUMS, CHECKSUMS_SIGNATURE].map((name) => join(dir, name));
}

/**
 * Makes the release with its files. It stays a draft until every file is there,
 * so the app's update check (which reads the newest release) never sees half of one.
 * `commit`: what the tag points at; only for the repository that has the source code.
 */
/** @param {Record<string, any>} release */
export function publishRelease({ repo = REPO, commit = "", version, tag, notes, ...sources }) {
  const slug = `${OWNER}/${repo}`;
  // A draft left behind by an earlier run that failed halfway is replaced.
  for (const r of releases(repo)) {
    if (r.draft && r.tag_name === tag) gh(["api", "-X", "DELETE", `repos/${slug}/releases/${r.id}`]);
  }
  // gh names each file after the file itself, so the files go to a folder under their final names.
  const dir = mkdtempSync(join(tmpdir(), "companion-release-"));
  try {
    const files = collectFiles(dir, /** @type {any} */ ({ version, ...sources }));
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

/** The repositories that still miss this version. Stops when none does. */
export function remaining(version) {
  // After an upload that failed halfway, only the repository that misses this version gets it.
  const repos = targets().filter((repo) => !isPublished(`v${version}`, repo));
  if (repos.length === 0) stop(`Version ${version} is already published.`);
  return repos;
}

/** Shows the checks by hand and stops unless they were done. */
async function askForChecks() {
  const list = checksByHand(readFileSync(join(ROOT, "docs", "testing.md"), "utf8"));
  console.log(`\nDid you try this on the Mac, with a replay open?\n\n${list.join("\n")}\n`);
  if (!process.stdin.isTTY) stop("Nobody can answer here. Do the checks, then add: -- --checked");
  const line = createInterface({ input: process.stdin, output: process.stdout });
  const answer = await line.question("Type yes to publish: ");
  line.close();
  if (!/^(y|yes|j|ja)$/i.test(answer.trim())) stop("Nothing is published. To try this version first: npm run dmg");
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
  const repos = dryRun ? [REPO] : remaining(version);
  if (!dryRun && !args.includes("--checked")) await askForChecks();

  process.env.TAURI_SIGNING_PRIVATE_KEY = key;
  process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD = password;
  build({ bundle: { createUpdaterArtifacts: true } });

  const dmg = newest(join(BUNDLE, "dmg"), `_${version}_aarch64.dmg`);
  const archive = newest(join(BUNDLE, "macos"), ".app.tar.gz");
  if (!dmg || !archive || !existsSync(`${archive}.sig`)) return stop("The build did not make the .dmg, .app.tar.gz and .sig files.");

  const since = lastVersionTag();
  const log = since ? git("log", "--first-parent", "-z", "--format=%B", `${since}..HEAD`) : "";
  const notes =
    notesAt >= 0 ? String(args[notesAt + 1] ?? "") : since ? notesFromMerges(log, prTitle) : "First published version.";
  const commit = git("rev-parse", "HEAD");
  const sbomFile = join(BUNDLE, SBOM);
  writeSbom(version, commit, sbomFile);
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
  console.log(`\nBuilt ${basename(dmg)}`);
  const sources = { version, dmg, archive, feedFile, sbomFile };
  if (dryRun) {
    writeFeed(REPO);
    const dir = join(BUNDLE, "upload");
    rmSync(dir, { recursive: true, force: true });
    mkdirSync(dir);
    collectFiles(dir, sources);
    console.log(`Dry run: nothing uploaded. The files are in ${dir}`);
    return;
  }

  for (const repo of repos) {
    writeFeed(repo);
    publishRelease({ repo, commit: repo === REPO ? commit : "", tag, notes, ...sources });
  }
  // Where "What's new" of the next version starts.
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
