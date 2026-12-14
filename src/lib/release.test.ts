import { describe, expect, it } from "vitest";
// @ts-expect-error Node type definitions are not installed
import { mkdtempSync, writeFileSync } from "node:fs";
// @ts-expect-error Node type definitions are not installed
import { tmpdir } from "node:os";
// @ts-expect-error Node type definitions are not installed
import { join } from "node:path";
import { assetName, ensureRepository, publishRelease, setHttp, downloadUrl, feedUrl, fixedDmgUrl, latestJson, notesFromMerges, PLATFORM, releaseBody } from "../../tools/release.mjs";
import tauriConf from "../../src-tauri/tauri.conf.json";

describe("publishing a version", () => {
  it("names the files without spaces", () => {
    expect(assetName("0.1.180", "dmg")).toBe("Companion-for-MultiViewer_0.1.180_aarch64.dmg");
    expect(assetName("0.1.180", "update")).toBe("Companion-for-MultiViewer_0.1.180_aarch64.app.tar.gz");
  });

  it("links to the files of a release", () => {
    expect(downloadUrl("v0.1.180", "a b.dmg")).toBe(
      "https://github.com/mveen/companion-for-multiviewer-releases/releases/download/v0.1.180/a%20b.dmg",
    );
  });

  it("puts latest.json exactly where the app looks for it", () => {
    expect(tauriConf.plugins.updater.endpoints).toEqual([feedUrl()]);
    expect(feedUrl()).toBe("https://github.com/mveen/companion-for-multiviewer-releases/releases/latest/download/latest.json");
  });

  it("writes latest.json in the format of Tauri's updater", () => {
    const feed = latestJson({
      version: "0.1.180",
      notes: "- Faster",
      date: new Date("2026-12-14T12:00:00.123Z"),
      url: "https://example.org/x.app.tar.gz",
      signature: "c2ln\n",
    });
    expect(feed).toEqual({
      version: "0.1.180",
      notes: "- Faster",
      pub_date: "2026-12-14T12:00:00Z",
      platforms: { [PLATFORM]: { url: "https://example.org/x.app.tar.gz", signature: "c2ln" } },
    });
    expect(PLATFORM).toBe("darwin-aarch64");
  });

  it("lists the merged pull requests as release notes", () => {
    const log = [
      "Merge pull request #72 from mveen/branch-a\n\nKnockout board: show the sector\n",
      "Merge pull request #71 from mveen/branch-b\n\nAbout view\n",
      "Fix a typo\n",
      "Merge branch 'main' into x\n",
    ].join("\u0000");
    expect(notesFromMerges(log)).toBe("- Knockout board: show the sector (#72)\n- About view (#71)\n- Fix a typo");
  });

  it("explains the first start on the release page", () => {
    const body = releaseBody("0.1.180", "- Faster");
    expect(body).toContain("Build 180.");
    expect(body).toContain("Companion-for-MultiViewer_0.1.180_aarch64.dmg");
    expect(body).toContain("Companion-for-MultiViewer.dmg");
    expect(fixedDmgUrl()).toBe("https://github.com/mveen/companion-for-multiviewer-releases/releases/latest/download/Companion-for-MultiViewer.dmg");
    expect(body).toContain("Open Anyway");
    expect(body).not.toMatch(/\n{3}/);
  });
});

describe("uploading to GitHub", () => {
  type Call = { method: string; url: string; body: unknown; type: string };

  /** A fake GitHub that remembers every request. */
  function fakeGitHub(existing: { repo: boolean }) {
    const calls: Call[] = [];
    setHttp(async (url: string, init: { method: string; headers: Record<string, string>; body?: unknown }) => {
      calls.push({ method: init.method, url, body: init.body, type: init.headers["Content-Type"] ?? "" });
      const json = (status: number, data: unknown) => new Response(data === null ? null : JSON.stringify(data), { status });
      if (init.method === "GET" && url.endsWith("/repos/mveen/companion-for-multiviewer-releases")) {
        return existing.repo ? json(200, { id: 1 }) : json(404, { message: "Not Found" });
      }
      if (init.method === "POST" && url.endsWith("/releases")) return json(201, { id: 77 });
      if (url.startsWith("https://uploads.github.com/")) return json(201, { id: 1 });
      return json(200, {});
    });
    return calls;
  }

  function files() {
    const dir = mkdtempSync(join(tmpdir(), "release-test-"));
    const path = (name: string, text: string) => {
      writeFileSync(join(dir, name), text);
      return join(dir, name);
    };
    return { dmg: path("a.dmg", "dmg"), archive: path("a.app.tar.gz", "tar"), feedFile: path("latest.json", "{}") };
  }

  it("makes the public repository only when it is missing", async () => {
    let calls = fakeGitHub({ repo: true });
    await ensureRepository("t");
    expect(calls.map((c) => c.method)).toEqual(["GET"]);

    calls = fakeGitHub({ repo: false });
    await ensureRepository("t");
    expect(calls[1].method).toBe("POST");
    expect(calls[1].url).toBe("https://api.github.com/user/repos");
    expect(JSON.parse(String(calls[1].body))).toMatchObject({ name: "companion-for-multiviewer-releases", private: false, auto_init: true });
  });

  it("uploads every file to a draft and only then publishes it as the newest", async () => {
    const calls = fakeGitHub({ repo: true });
    await publishRelease("t", { version: "0.1.180", tag: "v0.1.180", notes: "- x", ...files() });
    const create = calls[0];
    expect(create.url).toBe("https://api.github.com/repos/mveen/companion-for-multiviewer-releases/releases");
    expect(JSON.parse(String(create.body))).toMatchObject({ tag_name: "v0.1.180", draft: true });
    const uploads = calls.slice(1, 5).map((c) => decodeURIComponent(new URL(c.url).searchParams.get("name") ?? ""));
    expect(uploads).toEqual([
      "Companion-for-MultiViewer_0.1.180_aarch64.dmg",
      "Companion-for-MultiViewer.dmg",
      "Companion-for-MultiViewer_0.1.180_aarch64.app.tar.gz",
      "latest.json",
    ]);
    expect(calls[1].url).toContain("/releases/77/assets");
    expect(calls[4].type).toBe("application/json");
    const last = calls[5];
    expect(last.method).toBe("PATCH");
    expect(last.url).toBe("https://api.github.com/repos/mveen/companion-for-multiviewer-releases/releases/77");
    expect(JSON.parse(String(last.body))).toEqual({ draft: false, make_latest: "true" });
    expect(calls).toHaveLength(6);
  });

  it("stops with GitHub's answer when a request fails", async () => {
    setHttp(async () => new Response("Bad credentials", { status: 401 }));
    await expect(publishRelease("t", { version: "0.1.180", tag: "v0.1.180", notes: "", ...files() })).rejects.toThrow(/401.*Bad credentials/);
  });
});
