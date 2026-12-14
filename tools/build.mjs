// @ts-nocheck: a plain JavaScript build tool, run by Node; Node type definitions are not installed.
// `npm run dmg`: builds the app and the .dmg with the version 0.1.<build> (see
// tools/version.mjs), so the update check knows which build is running.
// Extra arguments are passed on to `tauri build`.

import { spawnSync } from "node:child_process";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { appVersion, baseVersion, buildNumber } from "./version.mjs";

/** The `--config` text for `tauri build`: the version, plus any extra settings. */
export function buildConfig(version, extra = {}) {
  return JSON.stringify({ version, ...extra });
}

/** Builds the app; returns the version it got. Stops the process when the build fails. */
export function build(extra = {}, args = []) {
  const version = appVersion(baseVersion(), buildNumber());
  console.log(`Building Companion for MultiViewer ${version}`);
  const tauri = new URL("../node_modules/.bin/tauri", import.meta.url).pathname;
  const result = spawnSync(tauri, ["build", "--config", buildConfig(version, extra), ...args], { stdio: "inherit" });
  if (result.status !== 0) process.exit(result.status ?? 1);
  return version;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  build({}, process.argv.slice(2));
}
