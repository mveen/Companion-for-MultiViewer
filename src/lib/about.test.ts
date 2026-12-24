// @ts-expect-error type error without @types/node package
import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  APP_ID,
  CAPABILITIES,
  CONNECTIONS,
  CSP,
  cspHosts,
  cspSources,
  filterPackages,
  licenceSummary,
  normaliseLicence,
  parseLicenceList,
  placePath,
  STORED,
  UPDATE_ENDPOINTS,
  UPDATE_KEY_ID,
  UPDATE_USER_AGENT,
  updateKeyId,
  UPDATE_REDIRECT_HOSTS,
  withLicence,
  type LicencedPackage,
} from "./about";
import { en } from "./i18n/locales/en";
import { nl } from "./i18n/locales/nl";

const root = new URL("../../", import.meta.url);
const read = (path: string): string => readFileSync(new URL(path, root), "utf8");

/** Every file under a folder (relative to the repository), recursively. */
function files(dir: string, test: RegExp): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(new URL(dir, root), { withFileTypes: true }) as { name: string; isDirectory(): boolean }[]) {
    const path = `${dir}/${entry.name}`;
    if (entry.isDirectory()) out.push(...files(path, test));
    else if (test.test(entry.name)) out.push(path);
  }
  return out;
}

const rustSources = files("src-tauri/src", /\.rs$/).map(read).join("\n");
const webSources = files("src", /\.(ts|svelte)$/)
  // about.ts names the source code address only as text; it never connects to it.
  .filter((f) => !/\.test\.ts$/.test(f) && !f.endsWith("/about.ts"))
  .map(read)
  .join("\n");

describe("the About view tells the truth about connections", () => {
  it("lists exactly the internet hosts the web pages are allowed to reach", () => {
    const listed = CONNECTIONS.filter((c) => c.from === "radar").flatMap((c) => c.hosts);
    expect([...listed].sort()).toEqual([...cspHosts(CSP)].sort());
  });

  it("lists every address the Rust core connects to", () => {
    const urls = [...rustSources.matchAll(/const DEFAULT_\w*URL: &str = "(https?:\/\/[^"]+)"/g)].map((m) => new URL(m[1]).host);
    // The update check: its address is in tauri.conf.json, read by the updater plugin.
    urls.push(...UPDATE_ENDPOINTS.map((u) => new URL(u).host), ...UPDATE_REDIRECT_HOSTS);
    expect(urls.length).toBeGreaterThan(0);
    const listed = CONNECTIONS.filter((c) => c.from === "app").flatMap((c) => c.hosts);
    expect([...new Set(urls)].sort()).toEqual([...listed].sort());
  });

  it("has every web host it lists in the code of the radar window, and no other", () => {
    const inCode = [...webSources.matchAll(/"https:\/\/([a-z0-9.-]+)/g)].map((m) => m[1]);
    const listed = CONNECTIONS.flatMap((c) => c.hosts);
    for (const host of inCode) expect(listed).toContain(host);
  });

  it("reads the policy directives", () => {
    expect(cspSources("default-src 'self'; connect-src 'self' https://a.example", "connect-src")).toEqual(["'self'", "https://a.example"]);
    expect(cspSources("default-src 'self'", "img-src")).toEqual([]);
    expect(cspHosts("connect-src 'self' ipc: https://a.example https://b.example:8443")).toEqual(["a.example", "b.example:8443"]);
    expect(cspSources(CSP, "script-src")).toEqual(["'self'"]);
  });
});

describe("the About view tells the truth about stored data", () => {
  it("lists every file the Rust core writes", () => {
    const written = [...rustSources.matchAll(/\.join\("([\w.-]+\.(?:json|log))"\)/g)]
      .map((m) => m[1])
      // Names used only in the Rust unit tests.
      .filter((n) => !["settings.json"].includes(n));
    const listed = STORED.filter((s) => s.place === "support" || s.place === "logs" || s.place === "cache").map((s) => s.name);
    expect([...new Set(written)].sort()).toEqual([...listed].sort());
  });

  it("lists every browser storage key the pages use", () => {
    const keys = [...webSources.matchAll(/"(companion\.\w+)"/g)].map((m) => m[1]);
    expect(keys.length).toBeGreaterThan(0);
    const listed = STORED.filter((s) => s.place === "webkit" || s.place === "phone").map((s) => s.name);
    expect([...new Set(keys)].sort()).toEqual([...listed].sort());
  });

  it("names the folders with the app's own identifier", () => {
    expect(APP_ID).toBe("com.mveen.companion-for-multiviewer");
    expect(placePath("support")).toBe("~/Library/Application Support/com.mveen.companion-for-multiviewer");
    expect(placePath("logs", "x")).toBe("~/Library/Logs/x");
  });
});

describe("the About view texts", () => {
  it("exist in every language for every connection and stored item", () => {
    for (const c of CONNECTIONS) {
      for (const part of ["name", "when", "sends", "why", "credit"]) {
        const key = `about.conn.${c.key}.${part}`;
        expect(en, key).toHaveProperty([key]);
        expect(nl, key).toHaveProperty([key]);
      }
    }
    for (const s of STORED) expect(en).toHaveProperty([s.text]);
    for (const c of CONNECTIONS) expect(en).toHaveProperty([`about.conn.${c.transport}`]);
  });

  it("show the permissions as built in", () => {
    expect(CAPABILITIES.config.windows).toEqual(["config"]);
    expect(CAPABILITIES.overlays.permissions).toContain("core:default");
    // Every capability file is shown.
    const shown = [CAPABILITIES.config, CAPABILITIES.overlays, ...CAPABILITIES.extra].map((c) => c.description);
    const built = files("src-tauri/capabilities", /\.json$/).map((f) => JSON.parse(read(f)).description as string);
    expect([...shown].sort()).toEqual([...built].sort());
  });
});

const pkg = (name: string, licence: string): LicencedPackage => ({ name, version: "1.0.0", licence, repository: "", source: "rust", texts: [] });

describe("the About view tells the truth about updates", () => {
  it("shows the number of the update key that is built in", () => {
    const conf = JSON.parse(read("src-tauri/tauri.conf.json"));
    const text = atob(conf.plugins.updater.pubkey);
    expect(UPDATE_KEY_ID).toMatch(/^[0-9A-F]{16}$/);
    expect(text).toContain(`minisign public key: ${UPDATE_KEY_ID}`);
    expect(updateKeyId(btoa("rubbish"))).toBe("");
  });

  it("names the updater that really makes the request", () => {
    expect(read("src-tauri/Cargo.lock")).toContain(`name = "${UPDATE_USER_AGENT}"`);
    for (const locale of [en, nl]) expect(locale["about.conn.updates.sends"]).toContain("{agent}");
  });

  it("the second address, for test versions, is at the same host", () => {
    const address = /TEST_VERSIONS: &str =\s*"([^"]+)"/.exec(read("src-tauri/src/updates.rs"))![1];
    expect(CONNECTIONS.find((c) => c.key === "updates")!.hosts).toContain(new URL(address).host);
  });

  it("no longer claims there is no update check, in any language", () => {
    for (const locale of [en, nl]) {
      const all = Object.entries(locale)
        .filter(([key]) => key.startsWith("about."))
        .map(([, text]) => text)
        .join("\n");
      expect(all).not.toMatch(/no (automatic )?update|never .*update|geen (automatische )?update|nooit .*update/i);
    }
  });
});

describe("licence list", () => {
  it("counts spellings of the same licence together", () => {
    expect(normaliseLicence("MIT/Apache-2.0")).toBe("Apache-2.0 OR MIT");
    expect(normaliseLicence("Apache-2.0 / MIT")).toBe("Apache-2.0 OR MIT");
    expect(normaliseLicence("MIT OR Apache-2.0")).toBe("Apache-2.0 OR MIT");
    expect(normaliseLicence("Apache-2.0 AND MIT")).toBe("Apache-2.0 AND MIT");
    expect(normaliseLicence(" ")).toBe("");
    const summary = licenceSummary([pkg("a", "MIT/Apache-2.0"), pkg("b", "Apache-2.0 OR MIT"), pkg("c", "MIT"), pkg("d", "")]);
    expect(summary).toEqual([
      { licence: "Apache-2.0 OR MIT", count: 2 },
      { licence: "?", count: 1 },
      { licence: "MIT", count: 1 },
    ]);
  });

  it("filters on name and licence", () => {
    const list = [pkg("tokio", "MIT"), pkg("ring", "Apache-2.0 AND ISC")];
    expect(filterPackages(list, "TOK").map((p) => p.name)).toEqual(["tokio"]);
    expect(filterPackages(list, "isc").map((p) => p.name)).toEqual(["ring"]);
    expect(filterPackages(list, "  ")).toHaveLength(2);
  });

  it("picks packages with exactly one licence, whatever the spelling", () => {
    const spelled = [pkg("a", "MIT/Apache-2.0"), pkg("b", "MIT"), pkg("c", "")];
    expect(withLicence(spelled, "Apache-2.0 OR MIT").map((p) => p.name)).toEqual(["a"]);
    expect(withLicence(spelled, "MIT").map((p) => p.name)).toEqual(["b"]);
    expect(withLicence(spelled, "?").map((p) => p.name)).toEqual(["c"]);
    expect(withLicence(spelled, "")).toHaveLength(3);
  });

  it("refuses a damaged file and drops broken entries", () => {
    expect(parseLicenceList(null)).toBeNull();
    expect(parseLicenceList({ npm: [] })).toBeNull();
    const parsed = parseLicenceList({ npm: [{ name: "svelte", version: "5", licence: "MIT", texts: ["a", 3] }, { bad: true }], rust: [], texts: { a: "text" } });
    expect(parsed?.npm).toEqual([{ name: "svelte", version: "5", licence: "MIT", repository: "", source: "npm", texts: ["a"] }]);
  });
});
