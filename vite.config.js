import { defineConfig } from "vite";
import { sveltekit } from "@sveltejs/kit/vite";
import adapter from "@sveltejs/adapter-static";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";
// @ts-expect-error type error without @types/node package
import process from "node:process";
import { licencesPlugin } from "./tools/licences.mjs";
import { appVersion, baseVersion, buildNumber, git } from "./tools/version.mjs";
const host = process.env.TAURI_DEV_HOST;

/**
 * Which build this is, shown in the config window (see src/lib/buildInfo.ts).
 * Collected anew on every build, so `npm run dmg` on another branch shows that branch.
 */
function collectBuildInfo() {
  const branch = git("rev-parse", "--abbrev-ref", "HEAD");
  const build = buildNumber();
  const commit = git("rev-parse", "--short=7", "HEAD");
  return {
    // The same version the app itself gets from tools/build.mjs: 0.1.<build>.
    version: appVersion(baseVersion(), build),
    // A shallow clone only knows its last few commits, so its count means nothing.
    build,
    branch: branch && branch !== "HEAD" ? branch : null,
    commit: commit || null,
    dirty: commit !== "" && git("status", "--porcelain", "--untracked-files=no") !== "",
    builtAt: new Date().toISOString(),
  };
}

// https://vite.dev/config/
export default defineConfig(() => ({
  // Version, build number, branch and commit for the config window.
  define: { __BUILD_INFO__: JSON.stringify(collectBuildInfo()) },
  // Tauri has no Node.js server, so the pages are built as a static single page app.
  // licencesPlugin writes licences.json (open-source packages in the app) for the About view.
  plugins: [
    sveltekit({ preprocess: vitePreprocess(), adapter: adapter({ fallback: "index.html" }) }),
    licencesPlugin({ cargoManifest: new URL("./src-tauri/Cargo.toml", import.meta.url).pathname }),
  ],

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || "127.0.0.1",
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
