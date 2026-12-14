// @ts-nocheck: a plain JavaScript build tool, run by Node; Node type definitions are not installed.
// The app's version number, the same everywhere: in the config window, in the
// About view, in the update check and in the name of the .dmg.
//
// The version is "<major>.<minor>.<build>", where major.minor come from
// src-tauri/tauri.conf.json and build is the number of commits up to this one
// (the build number the config window already shows). Every build of main is so
// newer than the one before it, which the update check needs: it only offers a
// version that is higher than the one running.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const TAURI_CONF = new URL("../src-tauri/tauri.conf.json", import.meta.url);

/** Output of a git command, or "" when git or the repository is missing. */
export function git(...args) {
  try {
    return String(execFileSync("git", args, { stdio: ["ignore", "pipe", "ignore"] })).trim();
  } catch {
    return "";
  }
}

/** The version written in tauri.conf.json, e.g. "0.1.0". */
export function baseVersion() {
  return String(JSON.parse(readFileSync(TAURI_CONF, "utf8")).version);
}

/** Number of commits up to this one, or null when git history is missing or shallow. */
export function buildNumber() {
  if (git("rev-parse", "--is-shallow-repository") === "true") return null;
  const count = Number.parseInt(git("rev-list", "--count", "HEAD"), 10);
  return Number.isFinite(count) && count > 0 ? count : null;
}

/** "0.1.0" + build 172 → "0.1.172"; without a build number the base version stays. */
export function appVersion(base, build) {
  const match = /^(\d+)\.(\d+)\.\d+$/.exec(String(base));
  if (!match || build === null || build === undefined) return String(base);
  return `${match[1]}.${match[2]}.${build}`;
}
