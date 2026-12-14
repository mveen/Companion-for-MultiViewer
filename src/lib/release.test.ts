import { describe, expect, it } from "vitest";
// @ts-expect-error Node type definitions are not installed
import { mkdtempSync, writeFileSync } from "node:fs";
// @ts-expect-error Node type definitions are not installed
import { tmpdir } from "node:os";
// @ts-expect-error Node type definitions are not installed
import { join } from "node:path";
import { assetName, ensureRepository, isPublished, publishRelease, setGh, downloadUrl, feedUrl, fixedDmgUrl, latestJson, notesFromMerges, PLATFORM, prTitle, releaseBody } from "../../tools/release.mjs";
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

  it("uses the current pull request title from GitHub when there is one", () => {
    const log = [
      "Merge pull request #78 from mveen/branch-a\n\nAutomatische tests bij elke PR\n",
      "Merge pull request #71 from mveen/branch-b\n\nAbout view\n",
    ].join("\u0000");
    const titles: Record<number, string> = { 78: "Run the tests automatically on every pull request" };
    expect(notesFromMerges(log, (n: number) => titles[n] ?? null)).toBe(
      "- Run the tests automatically on every pull request (#78)\n- About view (#71)",
    );
  });

  it("asks gh for a pull request's title in the source repository", () => {
    const calls: string[][] = [];
    setGh((args: string[]) => {
      calls.push(args);
      return "English title\n";
    });
    expect(prTitle(78)).toBe("English title");
    expect(calls[0]).toEqual(["api", "repos/mveen/Companion-for-MultiViewer/pulls/78", "--jq", ".title"]);
    setGh(() => null);
    expect(prTitle(78)).toBeNull();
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
  type Call = string[];

  /** A fake GitHub CLI that remembers every command. */
  function fakeGh(state: { repo: boolean; releases: { id: number; tag_name: string; draft: boolean }[] }) {
    const calls: Call[] = [];
    setGh((args: string[], opts?: { allowFail?: boolean }) => {
      calls.push(args);
      if (args[0] === "repo" && args[1] === "view") return state.repo ? "{}" : opts?.allowFail ? null : "";
      if (args[0] === "api" && args.length === 2) return JSON.stringify(state.releases);
      return "";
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

  it("makes the public repository only when it is missing", () => {
    let calls = fakeGh({ repo: true, releases: [] });
    ensureRepository();
    expect(calls).toHaveLength(1);

    calls = fakeGh({ repo: false, releases: [] });
    ensureRepository();
    expect(calls[1].slice(0, 4)).toEqual(["repo", "create", "mveen/companion-for-multiviewer-releases", "--public"]);
    expect(calls[1]).toContain("--add-readme");
  });

  it("counts only a finished release as published", () => {
    fakeGh({ repo: true, releases: [{ id: 1, tag_name: "v0.1.178", draft: true }] });
    expect(isPublished("v0.1.178")).toBe(false);
    fakeGh({ repo: true, releases: [{ id: 1, tag_name: "v0.1.178", draft: false }] });
    expect(isPublished("v0.1.178")).toBe(true);
  });

  it("replaces a half-finished draft, uploads every file to a draft, then publishes it as the newest", () => {
    const calls = fakeGh({ repo: true, releases: [{ id: 9, tag_name: "v0.1.180", draft: true }, { id: 8, tag_name: "v0.1.170", draft: false }] });
    publishRelease({ version: "0.1.180", tag: "v0.1.180", notes: "- x", ...files() });
    expect(calls[1]).toEqual(["api", "-X", "DELETE", "repos/mveen/companion-for-multiviewer-releases/releases/9"]);
    const create = calls[2];
    expect(create.slice(0, 2)).toEqual(["release", "create"]);
    expect(create[2]).toBe("v0.1.180");
    const uploaded = create.slice(3, create.indexOf("--repo")).map((a) => a.split("/").pop());
    expect(uploaded).toEqual([
      "Companion-for-MultiViewer_0.1.180_aarch64.dmg",
      "Companion-for-MultiViewer.dmg",
      "Companion-for-MultiViewer_0.1.180_aarch64.app.tar.gz",
      "latest.json",
    ]);
    expect(create[create.indexOf("--notes-file") + 1]).toMatch(/notes\.md$/);
    expect(create).toContain("--draft");
    expect(calls[3]).toEqual(["release", "edit", "v0.1.180", "--repo", "mveen/companion-for-multiviewer-releases", "--draft=false", "--latest"]);
    expect(calls).toHaveLength(4);
  });
});
