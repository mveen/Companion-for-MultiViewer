import { describe, expect, it } from "vitest";
import { assetName, downloadUrl, feedUrl, latestJson, notesFromMerges, PLATFORM, releaseBody } from "../../tools/release.mjs";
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
    expect(body).toContain("Open Anyway");
    expect(body).not.toMatch(/\n{3}/);
  });
});
