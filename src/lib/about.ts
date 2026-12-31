// What the About view says about connections, stored data and security. The facts
// live here as data, so about.test.ts can check them against the real code: the
// hosts against the Content Security Policy and the Rust client, the files against
// the Rust code and the browser storage keys against every page.
import type { MessageKey } from "./i18n/core";
import tauriConf from "../../src-tauri/tauri.conf.json";
import configCapability from "../../src-tauri/capabilities/config.json";
import overlayCapability from "../../src-tauri/capabilities/default.json";
import awayCapability from "../../src-tauri/capabilities/away.json";
import directorCapability from "../../src-tauri/capabilities/director.json";
import jumpsCapability from "../../src-tauri/capabilities/jumps.json";
import positionsCapability from "../../src-tauri/capabilities/positions.json";
import clicksCapability from "../../src-tauri/capabilities/clicks.json";
import visibilityCapability from "../../src-tauri/capabilities/visibility.json";

export const APP_ID: string = tauriConf.identifier;
export const SOURCE_URL = "https://github.com/mveen/Companion-for-MultiViewer";
/** Public page with every published version (made by tools/release.mjs). */
export const DOWNLOADS_URL = "https://github.com/mveen/Companion-for-MultiViewer/releases";
/** The form to report a problem; anyone can read what is in it. */
export const PROBLEM_FORM_URL = "https://github.com/mveen/Companion-for-MultiViewer/issues/new?template=problem.yml";

/** The Content Security Policy every window runs under, exactly as built into the app. */
export const CSP: string = tauriConf.app.security.csp;

/** The sources a policy directive allows, e.g. `connect-src` → ["'self'", "https://…"]. */
export function cspSources(csp: string, directive: string): string[] {
  for (const part of csp.split(";")) {
    const [name, ...sources] = part.trim().split(/\s+/);
    if (name === directive) return sources;
  }
  return [];
}

/** The internet hosts the web pages may reach: the https sources of `connect-src`. */
export function cspHosts(csp: string): string[] {
  return cspSources(csp, "connect-src")
    .filter((s) => s.startsWith("https://"))
    .map((s) => new URL(s).host);
}

export type ConnectionKey = "multiviewer" | "circuits" | "openf1" | "f1tv" | "updates" | "librewxr" | "openmeteo" | "openfreemap" | "rainviewer" | "hue" | "phone";

/** Where the app looks for a newer version (latest.json), exactly as built in. */
export const UPDATE_ENDPOINTS: string[] = tauriConf.plugins.updater.endpoints;
/**
 * The number of the key that update downloads must be signed with (minisign), read
 * from the public key built into the app. The private key is only on the maker's Mac.
 */
export function updateKeyId(pubkey: string): string {
  const text = atob(pubkey);
  return /minisign public key:\s*([0-9A-F]{16})/i.exec(text)?.[1].toUpperCase() ?? "";
}
export const UPDATE_KEY_ID: string = updateKeyId(tauriConf.plugins.updater.pubkey);
/** The updater names itself in every request, like a browser does; nothing else about you or your Mac. */
export const UPDATE_USER_AGENT = "tauri-plugin-updater";
/** GitHub sends release downloads on to this host. */
export const UPDATE_REDIRECT_HOSTS = ["release-assets.githubusercontent.com"];

export interface Connection {
  key: ConnectionKey;
  /** Empty when the address differs per home. */
  hosts: string[];
  /** "app" = the Rust core of the app; "radar" = the rain radar window. */
  from: "app" | "radar";
  /** Encrypted over the internet, only on your own Mac (MultiViewer), or within your own network: HTTPS, or encrypted by the page itself (your phone). */
  transport: "local" | "https" | "network" | "page";
}

export const CONNECTIONS: Connection[] = [
  { key: "multiviewer", hosts: ["127.0.0.1:10101"], from: "app", transport: "local" },
  { key: "hue", hosts: [], from: "app", transport: "network" },
  { key: "phone", hosts: [], from: "app", transport: "page" },
  { key: "circuits", hosts: ["api.multiviewer.app"], from: "app", transport: "https" },
  { key: "openf1", hosts: ["api.openf1.org"], from: "app", transport: "https" },
  { key: "f1tv", hosts: ["f1tv.formula1.com"], from: "app", transport: "https" },
  { key: "updates", hosts: [...new Set([...UPDATE_ENDPOINTS.map((u) => new URL(u).host), ...UPDATE_REDIRECT_HOSTS])], from: "app", transport: "https" },
  { key: "librewxr", hosts: ["api.librewxr.net"], from: "radar", transport: "https" },
  { key: "openmeteo", hosts: ["api.open-meteo.com"], from: "radar", transport: "https" },
  { key: "openfreemap", hosts: ["tiles.openfreemap.org"], from: "radar", transport: "https" },
  { key: "rainviewer", hosts: ["api.rainviewer.com", "tilecache.rainviewer.com"], from: "radar", transport: "https" },
];

export function connectionText(key: ConnectionKey, part: "name" | "when" | "sends" | "why" | "credit"): MessageKey {
  return `about.conn.${key}.${part}` as MessageKey;
}

/** "phone": not on the Mac, but in the browser of a paired phone. */
export type Place = "support" | "logs" | "webkit" | "cache" | "phone";

export interface StoredItem {
  place: Place;
  /** File name, or the browser storage key. */
  name: string;
  /** i18n key that says what is in it. */
  text: MessageKey;
}

/** Where each place is on a Mac; "" for the phone. */
export function placePath(place: Place, appId: string = APP_ID): string {
  switch (place) {
    case "support":
      return `~/Library/Application Support/${appId}`;
    case "logs":
      return `~/Library/Logs/${appId}`;
    case "webkit":
      return `~/Library/WebKit/${appId}`;
    case "cache":
      return `~/Library/Caches/${appId}`;
    case "phone":
      return "";
  }
}

export const STORED: StoredItem[] = [
  { place: "support", name: "window-positions.json", text: "about.store.positions" },
  { place: "support", name: "window-setups.json", text: "about.store.setups" },
  { place: "support", name: "always-on-top.json", text: "about.store.onTop" },
  { place: "support", name: "zoom.json", text: "about.store.zoom" },
  { place: "support", name: "config-window.json", text: "about.store.configSize" },
  { place: "support", name: "own-fonts.json", text: "about.store.fonts" },
  { place: "support", name: "hue-bridge.json", text: "about.store.hue" },
  { place: "support", name: "phone.json", text: "about.store.phone" },
  { place: "logs", name: "jumps.log", text: "about.store.jumps" },
  { place: "logs", name: "laptimer.log", text: "about.store.laptimer" },
  { place: "logs", name: "crash.log", text: "about.store.crash" },
  { place: "cache", name: "weekend.json", text: "about.store.weekend" },
  { place: "webkit", name: "companion.settings", text: "about.store.settings" },
  { place: "webkit", name: "companion.locale", text: "about.store.locale" },
  { place: "webkit", name: "companion.lastSetup", text: "about.store.lastSetup" },
  { place: "webkit", name: "companion.setupSession", text: "about.store.setupSession" },
  { place: "webkit", name: "companion.lookedForMultiViewer", text: "about.store.lookedForMultiViewer" },
  { place: "webkit", name: "companion.momentsFilter", text: "about.store.momentsFilter" },
  { place: "webkit", name: "companion.pitsTab", text: "about.store.pitsTab" },
  { place: "phone", name: "companion.phone", text: "about.store.onPhone" },
];

export const PLACES: Place[] = ["support", "logs", "webkit", "cache", "phone"];

export interface Capability {
  description: string;
  windows: string[];
  permissions: string[];
}

/** What each kind of window may ask of the app, exactly as built in. */
export const CAPABILITIES: { config: Capability; overlays: Capability; extra: Capability[] } = {
  config: configCapability,
  overlays: overlayCapability,
  /** What a few overlay windows may do on top of that. */
  extra: [jumpsCapability, awayCapability, directorCapability, positionsCapability, visibilityCapability, clicksCapability],
};

// ---- The list of open-source packages (licences.json, made by tools/licences.mjs) ----

export interface LicencedPackage {
  name: string;
  version: string;
  licence: string;
  repository: string;
  source: "npm" | "rust";
  texts: string[];
}

export interface LicenceList {
  target: string;
  npm: LicencedPackage[];
  rust: LicencedPackage[];
  texts: Record<string, string>;
}

/** Accepts only a well-formed list, so a damaged file shows a message instead of breaking the view. */
export function parseLicenceList(raw: unknown): LicenceList | null {
  if (!raw || typeof raw !== "object") return null;
  const value = raw as Partial<LicenceList>;
  if (!Array.isArray(value.npm) || !Array.isArray(value.rust) || !value.texts || typeof value.texts !== "object") return null;
  const ok = (p: unknown): p is LicencedPackage =>
    !!p && typeof p === "object" && typeof (p as LicencedPackage).name === "string" && typeof (p as LicencedPackage).version === "string";
  return {
    target: typeof value.target === "string" ? value.target : "",
    npm: value.npm.filter(ok).map((p) => normalise(p, "npm")),
    rust: value.rust.filter(ok).map((p) => normalise(p, "rust")),
    texts: value.texts,
  };
}

function normalise(p: LicencedPackage, source: "npm" | "rust"): LicencedPackage {
  return {
    name: p.name,
    version: p.version,
    licence: typeof p.licence === "string" ? p.licence : "",
    repository: typeof p.repository === "string" ? p.repository : "",
    source,
    texts: Array.isArray(p.texts) ? p.texts.filter((t) => typeof t === "string") : [],
  };
}

/**
 * The same licence is written in several ways ("MIT/Apache-2.0", "Apache-2.0 OR MIT"):
 * one spelling, alternatives in a fixed order, so the summary counts them together.
 */
export function normaliseLicence(licence: string): string {
  const text = licence.trim();
  if (!text) return "";
  if (/\bAND\b|\(/.test(text)) return text;
  const options = text.split(/\s*(?:\/|\bOR\b)\s*/).filter(Boolean);
  return [...new Set(options)].sort((a, b) => a.localeCompare(b, "en")).join(" OR ");
}

/** How many packages use each licence, most used first. */
export function licenceSummary(packages: LicencedPackage[]): { licence: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const p of packages) {
    const licence = normaliseLicence(p.licence) || "?";
    counts.set(licence, (counts.get(licence) ?? 0) + 1);
  }
  return [...counts]
    .map(([licence, count]) => ({ licence, count }))
    .sort((a, b) => b.count - a.count || a.licence.localeCompare(b.licence, "en"));
}

/** Packages whose name or licence contains the search text (case ignored). */
export function filterPackages(packages: LicencedPackage[], query: string): LicencedPackage[] {
  const q = query.trim().toLowerCase();
  if (!q) return packages;
  return packages.filter(
    (p) =>
      p.name.toLowerCase().includes(q) ||
      p.licence.toLowerCase().includes(q),
  );
}

/** Packages with exactly this licence, in its common spelling (as in licenceSummary); "" = all. */
export function withLicence(packages: LicencedPackage[], licence: string): LicencedPackage[] {
  if (!licence) return packages;
  return packages.filter((p) => (normaliseLicence(p.licence) || "?") === licence);
}
