import { describe, expect, it } from "vitest";
// @ts-expect-error Node type definitions are not installed
import { mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
// @ts-expect-error Node type definitions are not installed
import { tmpdir } from "node:os";
// @ts-expect-error Node type definitions are not installed
import { join } from "node:path";
import { assetName, checksByHand, collectFiles, isPublished, pointTestChannel, remaining, tagOf, testChannelVersion, testFeedUrl, publishRelease, setGh, downloadUrl, feedUrl, fixedDmgUrl, latestJson, notesFromMerges, OLD_REPO, PLATFORM, prTitle, releaseBody, targets } from "../../tools/release.mjs";
import { CHECKSUMS } from "../../tools/checksums.mjs";
import tauriConf from "../../src-tauri/tauri.conf.json";

describe("publishing a version", () => {
  it("names the files without spaces", () => {
    expect(assetName("0.1.180", "dmg")).toBe("Companion-for-MultiViewer_0.1.180_aarch64.dmg");
    expect(assetName("0.1.180", "update")).toBe("Companion-for-MultiViewer_0.1.180_aarch64.app.tar.gz");
  });

  it("asks about the checks by hand that are in the documentation", () => {
    const list = checksByHand(readFileSync(new URL("../../docs/testing.md", import.meta.url), "utf8"));
    expect(list.length).toBeGreaterThan(3);
    expect(list[0]).toMatch(/^1\. Open every window/);
    expect(list.join()).not.toContain("**");
  });

  it("links to the files of a release", () => {
    expect(downloadUrl("v0.1.180", "a b.dmg")).toBe(
      "https://github.com/mveen/Companion-for-MultiViewer/releases/download/v0.1.180/a%20b.dmg",
    );
  });

  it("puts latest.json exactly where the app looks for it", () => {
    expect(tauriConf.plugins.updater.endpoints).toEqual([feedUrl(), feedUrl(undefined, undefined, OLD_REPO)]);
    expect(feedUrl()).toBe("https://github.com/mveen/Companion-for-MultiViewer/releases/latest/download/latest.json");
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
      checksums: "SHA256SUMS.txt",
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

  it("leaves package updates by Dependabot out of the release notes", () => {
    const log = [
      "Merge pull request #150 from mveen/dependabot/npm_and_yarn/npm-1a2b\n\nBump the npm group\n",
      "Merge pull request #149 from mveen/branch-a\n\nAbout view\n",
    ].join("\u0000");
    expect(notesFromMerges(log)).toBe("- About view (#149)");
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
    expect(fixedDmgUrl()).toBe("https://github.com/mveen/Companion-for-MultiViewer/releases/latest/download/Companion-for-MultiViewer.dmg");
    expect(body).toContain("Open Anyway");
    expect(body).toContain("SECURITY.md#check-a-download");
    expect(readFileSync(new URL("../../SECURITY.md", import.meta.url), "utf8")).toContain("\n## Check a download\n");
    expect(body).not.toMatch(/\n{3}/);
  });

  it("says on the page of a test version that most people want another one", () => {
    const body = releaseBody("0.1.180", "- Faster", { test: true });
    expect(body).toContain("test version");
    expect(body).toContain("releases/latest");
    expect(body).toContain("Companion-for-MultiViewer_0.1.180_aarch64.dmg");
    // That name is only for the newest normal version.
    expect(body).not.toContain("Companion-for-MultiViewer.dmg");
  });

  it("puts test versions exactly where an app that wants them looks", () => {
    const rust = readFileSync(new URL("../../src-tauri/src/updates.rs", import.meta.url), "utf8");
    expect(rust).toContain(`"${testFeedUrl()}"`);
  });

  it("gives a test version a tag that “What's new” of the next normal version skips", () => {
    expect(tagOf("0.1.180")).toBe("v0.1.180");
    expect(tagOf("0.1.180", true)).toBe("test-v0.1.180");
    const source = readFileSync(new URL("../../tools/release.mjs", import.meta.url), "utf8");
    expect(source).toContain('"--match", "v*"');
  });
});

describe("uploading to GitHub", () => {
  type Call = string[];

  /** A fake GitHub CLI that remembers every command. */
  function fakeGh(state: { private?: boolean; archived?: boolean; releases: { id: number; tag_name: string; draft: boolean }[] }) {
    const calls: Call[] = [];
    setGh((args: string[]) => {
      calls.push(args);
      if (args[0] === "api" && args.length === 2) {
        if (args[1].includes("/releases")) return JSON.stringify(state.releases);
        const old = args[1].endsWith(OLD_REPO);
        return JSON.stringify({ private: !old && !!state.private, archived: old && !!state.archived });
      }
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
    return { dmg: path("a.dmg", "dmg"), archive: path("a.app.tar.gz", "tar"), feedFile: path("latest.json", "{}"), sbomFile: path("sbom.json", "{}"), signer: () => "signature" };
  }

  it("lists the checksum of every file as `shasum -a 256 -c` reads it, and signs that list", () => {
    const dir = mkdtempSync(join(tmpdir(), "release-files-"));
    const signed: string[] = [];
    const signer = (path: string, version: string) => {
      signed.push(`${version} ${readFileSync(path, "utf8")}`);
      return "signature";
    };
    collectFiles(dir, { version: "0.1.180", ...files(), signer });
    const list = readFileSync(join(dir, CHECKSUMS), "utf8");
    expect(signed).toEqual([`0.1.180 ${list}`]);
    // sha256 of "dmg", worked out with shasum.
    expect(list).toContain("00cbbd0ddbda2762798f7009838ed34ca1f12b93965813c7df22943bc62166d1  Companion-for-MultiViewer.dmg\n");
    const listed = list.trim().split("\n").map((line: string) => line.split("  ")[1]);
    expect(new Set([...listed, CHECKSUMS, `${CHECKSUMS}.minisig`])).toEqual(new Set(readdirSync(dir)));
  });

  it("also publishes in the old repository until that is archived", () => {
    fakeGh({ releases: [] });
    expect(targets()).toEqual(["Companion-for-MultiViewer", "companion-for-multiviewer-releases"]);
    fakeGh({ archived: true, releases: [] });
    expect(targets()).toEqual(["Companion-for-MultiViewer"]);
  });

  it("does not publish where nobody can download", () => {
    fakeGh({ private: true, releases: [] });
    expect(() => targets()).toThrow(/still private/);
  });

  it("gives the old repository its own release, without a commit it does not have", () => {
    const calls = fakeGh({ releases: [] });
    publishRelease({ repo: OLD_REPO, version: "0.1.180", tag: "v0.1.180", notes: "", ...files() });
    expect(calls[0]).toEqual(["api", "repos/mveen/companion-for-multiviewer-releases/releases?per_page=100"]);
    expect(calls[1][calls[1].indexOf("--repo") + 1]).toBe("mveen/companion-for-multiviewer-releases");
    expect(calls[1]).not.toContain("--target");
  });

  it("counts only a finished release as published", () => {
    fakeGh({ releases: [{ id: 1, tag_name: "v0.1.178", draft: true }] });
    expect(isPublished("v0.1.178")).toBe(false);
    fakeGh({ releases: [{ id: 1, tag_name: "v0.1.178", draft: false }] });
    expect(isPublished("v0.1.178")).toBe(true);
  });

  it("replaces a half-finished draft, uploads every file to a draft, then publishes it as the newest", () => {
    const calls = fakeGh({ releases: [{ id: 9, tag_name: "v0.1.180", draft: true }, { id: 8, tag_name: "v0.1.170", draft: false }] });
    publishRelease({ version: "0.1.180", tag: "v0.1.180", notes: "- x", commit: "abc", ...files() });
    expect(calls[1]).toEqual(["api", "-X", "DELETE", "repos/mveen/Companion-for-MultiViewer/releases/9"]);
    const create = calls[2];
    expect(create.slice(0, 2)).toEqual(["release", "create"]);
    expect(create[2]).toBe("v0.1.180");
    const uploaded = create.slice(3, create.indexOf("--repo")).map((a) => a.split("/").pop());
    expect(uploaded).toEqual([
      "Companion-for-MultiViewer_0.1.180_aarch64.dmg",
      "Companion-for-MultiViewer.dmg",
      "Companion-for-MultiViewer_0.1.180_aarch64.app.tar.gz",
      "latest.json",
      "sbom.cdx.json",
      "SHA256SUMS.txt",
      "SHA256SUMS.txt.minisig",
    ]);
    expect(create[create.indexOf("--notes-file") + 1]).toMatch(/notes\.md$/);
    expect(create).toContain("--draft");
    expect(create[create.indexOf("--target") + 1]).toBe("abc");
    expect(calls[3]).toEqual(["release", "edit", "v0.1.180", "--repo", "mveen/Companion-for-MultiViewer", "--draft=false", "--latest"]);
    expect(calls).toHaveLength(4);
  });

  describe("a test version", () => {
    const tag = "test-v0.1.180";

    it("is a pre-release that never becomes the newest, only in this repository", () => {
      const calls = fakeGh({ releases: [] });
      expect(targets({ test: true })).toEqual(["Companion-for-MultiViewer"]);
      calls.length = 0;
      publishRelease({ version: "0.1.180", tag, notes: "", commit: "abc", test: true, ...files() });
      const [, create, edit] = calls;
      expect(create.slice(0, 3)).toEqual(["release", "create", tag]);
      expect(create).toContain("--draft");
      expect(create).toContain("--prerelease");
      expect(create.some((a) => a.endsWith("/Companion-for-MultiViewer.dmg"))).toBe(false);
      expect(edit).toEqual(["release", "edit", tag, "--repo", "mveen/Companion-for-MultiViewer", "--draft=false", "--prerelease", "--latest=false"]);
    });

    /** `channel`: what the fixed address says now; null when it does not exist. */
    function fakeChannel(releases: { id: number; tag_name: string; draft: boolean }[], channel: string | null, draft = false) {
      const calls: Call[] = [];
      setGh((args: string[]) => {
        calls.push(args);
        if (args[0] === "api") return args[1].includes("/releases") ? JSON.stringify(releases) : JSON.stringify({ private: false, archived: false });
        if (args[1] === "download" && args[2] === "test-channel") return channel === null ? null : JSON.stringify({ version: channel });
        if (args[1] === "view") return channel && `${draft}\n`;
        return "";
      });
      return calls;
    }

    it("is found through one fixed address, made the first time", () => {
      const calls = fakeChannel([], null);
      pointTestChannel(tag);
      expect(calls.map((c) => c.slice(0, 3).join(" "))).toEqual([
        `release download ${tag}`,
        "release view test-channel",
        "release create test-channel",
        "release upload test-channel",
        "release edit test-channel",
      ]);
      expect(calls[2]).toContain("--prerelease");
      expect(calls[3]).toContain("--clobber");
      expect(calls[4]).toEqual(["release", "edit", "test-channel", "--repo", "mveen/Companion-for-MultiViewer", "--draft=false", "--prerelease", "--latest=false"]);
    });

    it("keeps the fixed address after the first time", () => {
      const calls = fakeChannel([], "0.1.170");
      pointTestChannel(tag);
      expect(calls.some((c) => c[1] === "create")).toBe(false);
      expect(testChannelVersion()).toBe("0.1.170");
    });

    it("after a run that stopped halfway, does only what is missing", () => {
      const published = { id: 1, tag_name: tag, draft: false };
      fakeChannel([{ ...published, draft: true }], "0.1.170");
      expect(remaining("0.1.180", { test: true })).toEqual({ repos: ["Companion-for-MultiViewer"], channel: true });
      fakeChannel([published], "0.1.170");
      expect(remaining("0.1.180", { test: true })).toEqual({ repos: [], channel: true });
      fakeChannel([published], "0.1.180", true);
      expect(remaining("0.1.180", { test: true })).toEqual({ repos: [], channel: true });
      fakeChannel([published], "0.1.180");
      expect(() => remaining("0.1.180", { test: true })).toThrow(/already published/);
    });

    it("can still become a normal version, but not the other way round", () => {
      fakeChannel([{ id: 1, tag_name: tag, draft: false }], "0.1.180");
      expect(remaining("0.1.180")).toEqual({ repos: ["Companion-for-MultiViewer", OLD_REPO], channel: false });
      fakeChannel([{ id: 1, tag_name: "v0.1.180", draft: false }], null);
      expect(() => remaining("0.1.180", { test: true })).toThrow(/normal version/);
    });
  });
});
