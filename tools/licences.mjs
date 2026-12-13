// @ts-nocheck: a plain JavaScript build tool, run by Node; Node type definitions are not installed.
// Which open-source packages end up in the app, with their licences and licence
// texts. Collected anew on every `npm run build` (also by `npm run dmg`), so the
// About view can never fall behind the code:
// - web side: exactly the npm packages that Vite bundled into the pages;
// - Rust side: the crates that `cargo metadata` lists for an Apple Silicon Mac
//   (normal dependencies, not test or build tools).
// The result is written as `licences.json` next to the pages (see vite.config.js).

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, isAbsolute, join } from "node:path";

/** Target the app is built for: the About view describes the Mac app. */
export const RUST_TARGET = "aarch64-apple-darwin";

const LICENCE_FILE = /^(licen[cs]e|copying|copyright|notice|unlicense)([-._ ].*)?$/i;
/** A licence file larger than this is not a licence text (some packages ship oddities). */
const MAX_TEXT = 256 * 1024;

/**
 * The folder of the npm package a bundled module comes from, or null when the
 * module is the app's own code. Handles scoped (`@scope/name`) and nested packages.
 */
export function npmPackageDir(moduleId) {
  const id = String(moduleId).replace(/^\0/, "").split("?")[0].replaceAll("\\", "/");
  const marker = "/node_modules/";
  const at = id.lastIndexOf(marker);
  if (at < 0) return null;
  const rest = id.slice(at + marker.length).split("/");
  const parts = rest[0].startsWith("@") ? 2 : 1;
  if (rest.length < parts || !rest[parts - 1]) return null;
  return id.slice(0, at + marker.length) + rest.slice(0, parts).join("/");
}

/** "MIT", "(MIT OR Apache-2.0)" or the old `licenses: [{type}]` form; "" when missing. */
export function npmLicence(pkg) {
  if (typeof pkg.license === "string") return pkg.license;
  if (pkg.license && typeof pkg.license.type === "string") return pkg.license.type;
  if (Array.isArray(pkg.licenses)) {
    const types = pkg.licenses.map((l) => (typeof l === "string" ? l : l?.type)).filter(Boolean);
    if (types.length > 0) return types.join(" OR ");
  }
  return "";
}

/** A web address for the source code, only when it is a plain https link. */
export function repositoryUrl(repository) {
  const raw = typeof repository === "string" ? repository : repository?.url;
  if (typeof raw !== "string") return "";
  const url = raw.replace(/^git\+/, "").replace(/\.git$/, "").replace(/^git:\/\//, "https://");
  if (/^github:/.test(url)) return `https://github.com/${url.slice(7)}`;
  if (/^[\w.-]+\/[\w.-]+$/.test(url)) return `https://github.com/${url}`;
  return /^https:\/\/[^\s]+$/.test(url) ? url : "";
}

/**
 * The Rust crates in the app: walks the dependency graph from the app itself,
 * following only normal dependencies (cargo metadata has already dropped the
 * ones for other platforms).
 */
export function rustPackages(metadata) {
  const nodes = new Map(metadata.resolve.nodes.map((n) => [n.id, n]));
  const packages = new Map(metadata.packages.map((p) => [p.id, p]));
  const root = metadata.resolve.root;
  const seen = new Set();
  const todo = [root];
  while (todo.length > 0) {
    const id = todo.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    for (const dep of nodes.get(id)?.deps ?? []) {
      if (dep.dep_kinds.some((k) => k.kind === null)) todo.push(dep.pkg);
    }
  }
  seen.delete(root);
  return [...seen]
    .map((id) => packages.get(id))
    .filter(Boolean)
    .map((p) => ({
      name: p.name,
      version: p.version,
      licence: p.license ?? (p.license_file ? "see licence file" : ""),
      repository: repositoryUrl(p.repository ?? ""),
      dir: dirname(p.manifest_path),
    }));
}

/** Runs cargo metadata for the Mac app. Throws with a readable message when cargo is missing. */
export function cargoMetadata(manifestPath) {
  const out = execFileSync(
    "cargo",
    ["metadata", "--format-version", "1", "--locked", "--filter-platform", RUST_TARGET, "--manifest-path", manifestPath],
    { stdio: ["ignore", "pipe", "pipe"], maxBuffer: 256 * 1024 * 1024 },
  );
  return JSON.parse(String(out));
}

/** The npm packages behind the bundled modules, read from their package.json. */
export function npmPackages(moduleIds) {
  const dirs = new Set();
  for (const id of moduleIds) {
    const dir = npmPackageDir(id);
    if (dir) dirs.add(dir);
  }
  const result = [];
  for (const dir of dirs) {
    let pkg;
    try {
      pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    } catch {
      continue;
    }
    if (!pkg.name || !pkg.version) continue;
    result.push({
      name: pkg.name,
      version: pkg.version,
      licence: npmLicence(pkg),
      repository: repositoryUrl(pkg.repository),
      dir,
    });
  }
  return result;
}

/** The licence files in a package folder, as text. */
export function licenceTexts(dir) {
  let names;
  try {
    names = readdirSync(dir);
  } catch {
    return [];
  }
  const texts = [];
  for (const name of names.filter((n) => LICENCE_FILE.test(n)).sort()) {
    try {
      const path = join(dir, name);
      const info = statSync(path);
      if (!info.isFile() || info.size > MAX_TEXT) continue;
      const text = readFileSync(path, "utf8").replace(/\r\n/g, "\n").trim();
      if (text) texts.push(text);
    } catch {
      /* unreadable: skip that file */
    }
  }
  return texts;
}

/**
 * The list for the About view: packages sorted by name, each pointing to its
 * licence texts by id. Identical texts (the Apache licence, say) are stored once.
 */
export function buildLicenceList({ npm, rust }, readTexts = licenceTexts) {
  const texts = {};
  const entry = (source) => (p) => {
    const ids = readTexts(p.dir).map((text) => {
      const id = createHash("sha256").update(text).digest("hex").slice(0, 12);
      texts[id] = text;
      return id;
    });
    return { name: p.name, version: p.version, licence: p.licence, repository: p.repository, source, texts: ids };
  };
  const byName = (a, b) => a.name.localeCompare(b.name, "en") || a.version.localeCompare(b.version, "en");
  const unique = (list) => [...new Map(list.map((p) => [`${p.name}@${p.version}`, p])).values()];
  return {
    target: RUST_TARGET,
    npm: unique(npm).map(entry("npm")).sort(byName),
    rust: unique(rust).map(entry("rust")).sort(byName),
    texts,
  };
}

/**
 * Vite plugin: after the pages are bundled, writes `licences.json` with what is
 * really in them plus the Rust crates. The build stops when the Rust list cannot be
 * made, so an app never ships with an empty or outdated list.
 */
export function licencesPlugin({ cargoManifest }) {
  let isSsr = false;
  let root = "";
  return {
    name: "companion-licences",
    apply: "build",
    configResolved(config) {
      isSsr = Boolean(config.build.ssr);
      root = config.root;
    },
    generateBundle(_options, bundle) {
      // SvelteKit also bundles a server part for prerendering: that is not in the app.
      const consumer = this.environment?.config?.consumer;
      if (consumer ? consumer !== "client" : isSsr) return;
      const ids = [...this.getModuleIds()];
      // Files such as fonts, pulled in by a CSS @import, are assets rather than modules.
      for (const output of Object.values(bundle)) {
        if (output.type !== "asset") continue;
        for (const file of output.originalFileNames ?? []) ids.push(isAbsolute(file) ? file : join(root, file));
      }
      const npm = npmPackages(ids);
      // Vite's own small helpers (module preloading) come from virtual modules.
      if (ids.some((id) => String(id).startsWith("\0vite/"))) {
        const viteDir = npmPackageDir(new URL(import.meta.resolve("vite")).pathname);
        if (viteDir) npm.push(...npmPackages([`${viteDir}/package.json`]));
      }
      let rust;
      try {
        rust = rustPackages(cargoMetadata(cargoManifest));
      } catch (e) {
        this.error(`Could not list the Rust crates for the About view (is cargo installed?): ${e.message}`);
      }
      const list = buildLicenceList({ npm, rust });
      this.emitFile({ type: "asset", fileName: "licences.json", source: JSON.stringify(list) });
    },
  };
}
