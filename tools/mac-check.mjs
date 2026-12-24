// Checks the Mac-only code (#[cfg(target_os = "macos")]) on Linux: `npm run mac-check`.
//
// Clippy does not make a program, so it needs no Mac and nothing from Apple: only what Rust itself
// knows about macOS. It finds what the compiler would find on a Mac. It does not link or run anything;
// that is what .github/workflows/mac.yml and trying the app are for.
//
// On a Mac this is not needed: there `npm run verify` reads the same code.

import { spawnSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const TARGET = "aarch64-apple-darwin"; // Apple silicon, like the app
const root = join(dirname(fileURLToPath(import.meta.url)), "..");

if (process.platform !== "linux") {
  console.error("This check is for Linux. On a Mac, npm run verify checks the same code.");
  process.exit(1);
}

// A few packages contain some C, which needs the header files of Apple. Nothing is linked here, so an
// empty file in place of the compiled C is enough. Questions about the compiler itself go to clang.
const folder = join(root, "src-tauri/target/mac-check");
const compiler = join(folder, "cc");
mkdirSync(folder, { recursive: true });
writeFileSync(
  compiler,
  `#!/bin/sh
last=
for a; do
  if [ "$last" = -o ]; then : > "$a"; exit 0; fi
  last=$a
done
exec clang "$@"
`,
  { mode: 0o755 },
);

// Tauri wants to see the folder with the web build; empty is enough here.
mkdirSync(join(root, "build"), { recursive: true });

/** @param {string} command @param {string[]} args */
function run(command, args) {
  const env = { ...process.env, CC_aarch64_apple_darwin: compiler, AR_aarch64_apple_darwin: "ar" };
  const { status, error } = spawnSync(command, args, { cwd: root, env, stdio: "inherit" });
  if (error) console.error(`${command}: ${error.message}`);
  if (status !== 0) process.exit(status ?? 1);
}

run("rustup", ["target", "add", TARGET]);
run("cargo", [
  "clippy",
  "--locked",
  "--manifest-path",
  "src-tauri/Cargo.toml",
  "--target",
  TARGET,
  "--all-targets",
  "--",
  "-D",
  "warnings",
]);
