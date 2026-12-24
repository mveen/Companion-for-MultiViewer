// `npm run latest`: brings this folder to the newest `main`, ready to build. npm itself sometimes
// rewrites package-lock.json, and git then refuses to pull; that change is undone first. Any
// other change stays, and git stops when it is in the way.

import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

/** Undoes a change in package-lock.json that npm made by itself: package.json is then unchanged. */
export function undoLockChange(folder) {
  const changed = (/** @type {string} */ file) =>
    String(execFileSync("git", ["status", "--porcelain", "--", file], { cwd: folder })).trim() !== "";
  if (!changed("package-lock.json") || changed("package.json")) return false;
  execFileSync("git", ["restore", "--staged", "--worktree", "package-lock.json"], { cwd: folder });
  return true;
}

/** Undoes npm's own change, and pulls the newest `main`. */
export function pull(folder) {
  if (undoLockChange(folder)) console.log("Undid npm's own change in package-lock.json");
  execFileSync("git", ["switch", "main"], { cwd: folder, stdio: "inherit" });
  execFileSync("git", ["pull", "--ff-only"], { cwd: folder, stdio: "inherit" });
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  const root = fileURLToPath(new URL("..", import.meta.url));
  try {
    pull(root);
    execFileSync("npm", ["ci"], { cwd: root, stdio: "inherit" });
  } catch {
    console.error("\nStopped: the message above says why. Nothing was built.");
    process.exit(1);
  }
}
