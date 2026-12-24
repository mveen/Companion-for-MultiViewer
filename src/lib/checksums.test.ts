// The checksums and the package list of a release (tools/checksums.mjs and tools/sbom.mjs), and
// how the daily check reads them. Signed with a throwaway key by the real Tauri CLI.
// @ts-expect-error Node type definitions are not installed
import { execFileSync } from "node:child_process";
// @ts-expect-error Node type definitions are not installed
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
// @ts-expect-error Node type definitions are not installed
import { tmpdir } from "node:os";
// @ts-expect-error Node type definitions are not installed
import { join } from "node:path";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import tauriConf from "../../src-tauri/tauri.conf.json";
import { CHECKSUMS, CHECKSUMS_SIGNATURE, checkSignature, checksumList, minisignKey, parseChecksums, signedVersion } from "../../tools/checksums.mjs";
import { checkChecksums } from "../../tools/health-check.mjs";
import { FIXED_DMG, sign } from "../../tools/release.mjs";
import { packageUrl, SBOM, sbom } from "../../tools/sbom.mjs";

const read = (path: string): string => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

describe("the list of checksums", () => {
  const sum = "a".repeat(64);

  it("is read back as it was made", () => {
    const list = checksumList([["a.dmg", "one"], ["latest.json", "two"]]);
    expect([...parseChecksums(list)!.keys()]).toEqual(["a.dmg", "latest.json"]);
  });

  it("is refused in another form", () => {
    expect(parseChecksums("")).toBeNull();
    expect(parseChecksums(`${sum}  ../a.dmg\n`)).toBeNull();
    expect(parseChecksums(`${sum}  a.dmg\n<html>\n`)).toBeNull();
  });
});

describe("signing the checksums", () => {
  const dir: string = mkdtempSync(join(tmpdir(), "checksums-test-"));
  const tauri = new URL("../../node_modules/.bin/tauri", import.meta.url).pathname;
  let pubkey = "";
  let otherKey = "";

  function newKey(name: string): string {
    execFileSync(tauri, ["signer", "generate", "--ci", "-w", join(dir, name), "-p", "secret"], { stdio: "ignore" });
    return readFileSync(join(dir, `${name}.pub`), "utf8").trim();
  }
  function signed(text: string, version: string): string {
    const path = join(dir, "list.txt");
    writeFileSync(path, text);
    return sign(path, version, pubkey);
  }

  beforeAll(() => {
    pubkey = newKey("key");
    otherKey = newKey("other");
    vi.stubEnv("TAURI_SIGNING_PRIVATE_KEY", readFileSync(join(dir, "key"), "utf8"));
    vi.stubEnv("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", "secret");
  }, 60_000);
  afterAll(() => {
    vi.unstubAllEnvs();
  });

  it("gives a signature that fits only this list, this key and this version", () => {
    const signature = signed("list\n", "0.1.410");
    const comment = checkSignature("list\n", signature, pubkey);
    expect(signedVersion(comment)).toBe("0.1.410");
    expect(checkSignature("other list\n", signature, pubkey)).toBeNull();
    expect(checkSignature("list\n", signature, otherKey)).toBeNull();
    expect(checkSignature("list\n", signature.replace("0.1.410", "0.1.411"), pubkey)).toBeNull();
    for (const damaged of ["", "<html>", signature.split("\n").slice(0, 2).join("\n")]) {
      expect(checkSignature("list\n", damaged, pubkey)).toBeNull();
    }
  });

  it("stops when the app would not accept the signature", () => {
    const path = join(dir, "list.txt");
    writeFileSync(path, "list\n");
    expect(() => sign(path, "0.1.410", otherKey)).toThrow(/does not fit the public key/);
  });

  describe("the daily check", () => {
    const update = "Companion-for-MultiViewer_0.1.410_aarch64.app.tar.gz";
    const feed = { version: "0.1.410", platforms: { "darwin-aarch64": { url: `https://github.com/o/r/releases/download/v0.1.410/${update}` } } };

    function release(change: Record<string, string | null> = {}, { leaveOut = "", version = "0.1.410" } = {}) {
      const files: Record<string, string | null> = { [FIXED_DMG]: "dmg", [update]: "tar", "latest.json": "{}", [SBOM]: "{}" };
      const list = checksumList(Object.entries(files).filter(([name]) => name !== leaveOut) as [string, string][]);
      Object.assign(files, { [CHECKSUMS]: list, [CHECKSUMS_SIGNATURE]: signed(list, version) }, change);
      const get = async (url: string) => {
        const text = files[url.replace("https://example.org/", "")] ?? null;
        return new Response(text, { status: text === null ? 404 : 200 });
      };
      return checkChecksums({ folder: "https://example.org/", feed, pubkey }, get);
    }

    it("is happy with a complete release", async () => {
      expect(await release()).toEqual([]);
    });

    it("notices a changed file, a changed list and a missing one", async () => {
      expect(await release({ [FIXED_DMG]: "changed" })).toEqual([`${FIXED_DMG} has another checksum than the one that was signed.`]);
      expect(await release({ [CHECKSUMS]: checksumList([[FIXED_DMG, "changed"]]) })).toEqual(["The signature of the checksums does not fit the key for updates."]);
      expect(await release({}, { version: "0.1.400" })).toEqual(["The checksums were signed for another version."]);
      expect(await release({}, { leaveOut: update })).toEqual([`${update} has no checksum.`]);
      await expect(release({ [CHECKSUMS]: null })).rejects.toThrow("SHA256SUMS.txt cannot be downloaded (HTTP 404).");
    });
  });
});

describe("checking a download by hand", () => {
  it("names the key that is built into the app", () => {
    expect(minisignKey(tauriConf.plugins.updater.pubkey)).toMatch(/^RW[\w+/]{54}$/);
    expect(read("SECURITY.md")).toContain(minisignKey(tauriConf.plugins.updater.pubkey));
  });
});

describe("the list of packages (SBOM)", () => {
  const list = {
    target: "aarch64-apple-darwin",
    npm: [{ source: "npm", name: "@tauri-apps/api", version: "2.9.0", licence: "Apache-2.0 OR MIT", repository: "https://github.com/tauri-apps/tauri" }],
    rust: [
      { source: "rust", name: "ring", version: "0.17.14", licence: "Apache-2.0 AND ISC", repository: "" },
      { source: "rust", name: "old", version: "1.0.0", licence: "MIT/Apache-2.0", repository: "" },
      { source: "rust", name: "own", version: "1.0.0+a", licence: "see licence file", repository: "" },
    ],
  };
  const make = (packages: object = list) =>
    sbom({ list: packages, version: "0.1.410", commit: "abc123", repository: "https://github.com/o/r", date: new Date(0), tools: { rust: "rustc 1.97.0" }, id: "id" });

  it("names npm and Rust packages the way other tools know them", () => {
    expect(make().components.map((c: { purl: string }) => c.purl)).toEqual([
      "pkg:npm/%40tauri-apps/api@2.9.0",
      "pkg:cargo/ring@0.17.14",
      "pkg:cargo/old@1.0.0",
      "pkg:cargo/own@1.0.0%2Ba",
    ]);
    expect(packageUrl(list.rust[0])).toBe("pkg:cargo/ring@0.17.14");
  });

  it("writes licences as expressions, and as a name when they are none", () => {
    expect(make().components.map((c: { licenses?: unknown }) => c.licenses)).toEqual([
      [{ expression: "Apache-2.0 OR MIT" }],
      [{ expression: "Apache-2.0 AND ISC" }],
      [{ expression: "MIT OR Apache-2.0" }],
      [{ license: { name: "see licence file" } }],
    ]);
  });

  it("says which code it was built from", () => {
    const { metadata } = make();
    expect(metadata.component.version).toBe("0.1.410");
    expect(metadata.component.externalReferences[0].url).toBe("https://github.com/o/r/tree/abc123");
    expect(metadata.properties).toContainEqual({ name: "companion:commit", value: "abc123" });
  });

  it("is never made empty", () => {
    expect(() => make({ ...list, rust: [] })).toThrow(/empty/);
    expect(() => make({})).toThrow(/empty/);
  });
});
