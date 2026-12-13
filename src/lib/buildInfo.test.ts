import { describe, expect, it } from "vitest";
import { buildInfo, builtAtLabel, sourceLabel, UNKNOWN_BUILD, versionLabel, type BuildInfo } from "./buildInfo";

const full: BuildInfo = {
  version: "0.1.0",
  build: 312,
  branch: "momenten-sync",
  commit: "1505b98",
  dirty: false,
  builtAt: "2026-12-09T12:50:00.000Z",
};

describe("buildInfo", () => {
  it("falls back to an unknown build outside a real build (tests)", () => {
    expect(buildInfo).toEqual(UNKNOWN_BUILD);
  });

  it("shows version and build number", () => {
    expect(versionLabel(full)).toBe("v0.1.0 (build 312)");
    expect(versionLabel({ ...full, build: null })).toBe("v0.1.0");
  });

  it("shows branch and commit", () => {
    expect(sourceLabel(full, "local changes")).toBe("momenten-sync");
    expect(sourceLabel({ ...full, branch: null }, "local changes")).toBe("");
    expect(sourceLabel({ ...full, branch: "main" }, "local changes")).toBe("");
    expect(sourceLabel(UNKNOWN_BUILD, "local changes")).toBe("");
  });

  it("never shows the commit hash, and marks uncommitted changes", () => {
    expect(sourceLabel({ ...full, dirty: true }, "x")).not.toContain("1505b98");
    expect(sourceLabel({ ...full, dirty: true }, "local changes")).toBe("momenten-sync + local changes");
    expect(sourceLabel({ ...full, branch: "main", dirty: true }, "local changes")).toBe("local changes");
    expect(sourceLabel({ ...UNKNOWN_BUILD }, "local changes")).toBe("");
  });

  it("formats the build moment in the given language and time zone", () => {
    expect(builtAtLabel(full, "en", "Europe/Amsterdam")).toBe("9 Dec 2026, 13:50");
    expect(builtAtLabel(full, "nl", "Europe/Amsterdam")).toMatch(/^9 dec 2026.*13:50$/);
    expect(builtAtLabel(UNKNOWN_BUILD, "en")).toBe("");
    expect(builtAtLabel({ ...full, builtAt: "nonsense" }, "en")).toBe("");
  });
});
