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
    expect(sourceLabel(full, "local changes")).toBe("momenten-sync @ 1505b98");
    expect(sourceLabel({ ...full, branch: null }, "local changes")).toBe("1505b98");
    expect(sourceLabel({ ...full, commit: null }, "local changes")).toBe("momenten-sync");
    expect(sourceLabel(UNKNOWN_BUILD, "local changes")).toBe("");
  });

  it("marks uncommitted changes, but only when there is something to mark", () => {
    expect(sourceLabel({ ...full, dirty: true }, "local changes")).toBe("momenten-sync @ 1505b98 + local changes");
    expect(sourceLabel({ ...UNKNOWN_BUILD, dirty: true }, "local changes")).toBe("");
  });

  it("formats the build moment in the given language and time zone", () => {
    expect(builtAtLabel(full, "en-GB", "Europe/Amsterdam")).toBe("9 Dec 2026, 13:50");
    expect(builtAtLabel(full, "nl", "Europe/Amsterdam")).toMatch(/^9 dec 2026.*13:50$/);
    expect(builtAtLabel(UNKNOWN_BUILD, "en")).toBe("");
    expect(builtAtLabel({ ...full, builtAt: "nonsense" }, "en")).toBe("");
  });
});
