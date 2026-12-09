// Which build of the app is running: version, build number, git branch and commit.
// vite.config.js collects these from git each time the app is built (also by
// `npm run dmg`) and bakes them in as __BUILD_INFO__, so the config window can
// show exactly which branch or PR you are testing.

export interface BuildInfo {
  /** App version from src-tauri/tauri.conf.json, e.g. "0.1.0". */
  version: string;
  /** Number of commits up to this one; null when git history is missing or shallow. */
  build: number | null;
  /** Git branch, or null when unknown (no git, or a detached checkout). */
  branch: string | null;
  /** Short commit hash, or null when unknown. */
  commit: string | null;
  /** True when the build had uncommitted changes, so the commit alone doesn't describe it. */
  dirty: boolean;
  /** Moment of the build, ISO 8601. */
  builtAt: string;
}

declare const __BUILD_INFO__: BuildInfo | undefined;

/** Used by unit tests and `vite dev` without git; never shows an empty line. */
export const UNKNOWN_BUILD: BuildInfo = {
  version: "0.0.0",
  build: null,
  branch: null,
  commit: null,
  dirty: false,
  builtAt: "",
};

export const buildInfo: BuildInfo =
  typeof __BUILD_INFO__ !== "undefined" && __BUILD_INFO__ ? __BUILD_INFO__ : UNKNOWN_BUILD;

/** "v0.1.0 (build 312)": the version and, when known, the build number. */
export function versionLabel(info: BuildInfo): string {
  return info.build === null ? `v${info.version}` : `v${info.version} (build ${info.build})`;
}

/** "momenten-sync @ 1505b98", plus a marker for uncommitted changes; "" when unknown. */
export function sourceLabel(info: BuildInfo, localChanges: string): string {
  const parts: string[] = [];
  if (info.branch && info.commit) parts.push(`${info.branch} @ ${info.commit}`);
  else if (info.commit) parts.push(info.commit);
  else if (info.branch) parts.push(info.branch);
  if (info.dirty && parts.length > 0) parts.push(localChanges);
  return parts.join(" + ");
}

/** The build moment in the reader's language and time zone, or "" when unknown. */
export function builtAtLabel(info: BuildInfo, locale: string, timeZone?: string): string {
  if (!info.builtAt) return "";
  const date = new Date(info.builtAt);
  if (Number.isNaN(date.getTime())) return "";
  return new Intl.DateTimeFormat(locale, {
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    timeZone,
  }).format(date);
}
