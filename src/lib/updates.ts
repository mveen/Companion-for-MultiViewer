// Looking for and installing a newer version of Companion: the steps the update
// bar in the configuration window goes through, and how it words them.
// Pure functions (no Svelte, no Tauri) so they are covered by updates.test.ts;
// updater.svelte.ts does the real work with Tauri's updater.
//
// How it works: the app downloads one small file (latest.json) from the address in
// src-tauri/tauri.conf.json, and with test versions on also the one of the newest test
// version (src-tauri/src/updates.rs). Only when that names a higher version does the bar offer
// it. Nothing is downloaded or installed until you press Install; the download must
// carry a signature made with the project's private key, or it is refused.

import type { MessageKey } from "./i18n/core";

export type UpdatePhase =
  /** Nothing to show. */
  | { kind: "idle" }
  /** Asking whether there is a newer version. `manual`: asked from the menu or the button. */
  | { kind: "checking"; manual: boolean }
  /** Asked by hand and there is nothing newer. `testFailed`: no test version could be found. */
  | { kind: "upToDate"; testFailed: boolean }
  | { kind: "available"; version: string; notes: string; test: boolean }
  /** `total` is null when the server does not say how large the download is. */
  | { kind: "downloading"; version: string; received: number; total: number | null }
  /** Installed; the app restarts. */
  | { kind: "restarting"; version: string }
  | { kind: "failed"; step: "check" | "install"; message: string };

/** The build number in a version: "0.1.180" → 180. Null when it is not of that form. */
export function buildOf(version: string): number | null {
  const match = /^v?\d+\.\d+\.(\d+)$/.exec(version.trim());
  return match ? Number(match[1]) : null;
}

/** "build 180", the way the config window already names builds; else "v1.2.3-beta". */
export function versionName(version: string): string {
  const build = buildOf(version);
  return build === null ? `v${version.replace(/^v/, "")}` : `build ${build}`;
}

/** Whole percent of the download, or null when the size is unknown. */
export function progressPercent(received: number, total: number | null): number | null {
  if (total === null || !(total > 0)) return null;
  return Math.max(0, Math.min(100, Math.floor((received / total) * 100)));
}

/** Download size in MB with one decimal: 4.2. */
export function megabytes(bytes: number): string {
  return (Math.max(0, bytes) / 1_000_000).toFixed(1);
}

/** Text of an error, whatever was thrown. */
export function errorText(e: unknown): string {
  if (e instanceof Error) return e.message;
  if (typeof e === "string") return e;
  try {
    return JSON.stringify(e) ?? String(e);
  } catch {
    return String(e);
  }
}

/**
 * What the user can do about a failure, in plain words. The technical message is
 * shown below it, small, for a bug report.
 */
export function failureHint(step: "check" | "install", message: string): MessageKey {
  const m = message.toLowerCase();
  // The app runs from the .dmg, or from Downloads (macOS then runs it from a hidden
  // read-only copy): the update cannot replace it there.
  if (step === "install" && /read-only|permission denied|operation not permitted|apptranslocation|\/volumes\/|mount point/.test(m)) {
    return "update.error.move";
  }
  if (/signature|minisign|public key|pubkey/.test(m)) return "update.error.signature";
  if (/dns|network|connect|timed out|timeout|offline|resolve|unreachable|tls|certificate/.test(m)) {
    return "update.error.network";
  }
  return step === "check" ? "update.error.check" : "update.error.install";
}

/**
 * Whether what was found may still be shown: not a test version when those were switched off in
 * the meantime.
 */
export function stillWanted(found: { test: boolean }, testVersions: boolean): boolean {
  return !found.test || testVersions;
}

/** Whether the bar has something to show. A silent check at startup only shows a found update. */
export function barVisible(phase: UpdatePhase): boolean {
  if (phase.kind === "idle") return false;
  if (phase.kind === "checking") return phase.manual;
  return true;
}
