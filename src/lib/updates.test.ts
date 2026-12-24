import { describe, expect, it } from "vitest";
import { appVersion } from "../../tools/version.mjs";
import { buildConfig } from "../../tools/build.mjs";
import { en } from "./i18n/locales/en";
import { nl } from "./i18n/locales/nl";
import {
  barVisible,
  buildOf,
  errorText,
  failureHint,
  megabytes,
  progressPercent,
  stillWanted,
  versionName,
  type UpdatePhase,
} from "./updates";

describe("the version number", () => {
  it("is major.minor from tauri.conf.json plus the build number", () => {
    expect(appVersion("0.1.0", 172)).toBe("0.1.172");
    expect(appVersion("2.3.9", 5)).toBe("2.3.5");
  });

  it("keeps the written version without a build number", () => {
    expect(appVersion("0.1.0", null)).toBe("0.1.0");
    expect(appVersion("0.1.0-beta", 4)).toBe("0.1.0-beta");
  });

  it("goes up with every build, as the update check needs", () => {
    // Compared as numbers, not text: build 1000 is newer than build 999.
    const [a, b] = [appVersion("0.1.0", 999), appVersion("0.1.0", 1000)];
    expect(buildOf(b)! > buildOf(a)!).toBe(true);
  });

  it("is passed to tauri build as configuration", () => {
    expect(JSON.parse(buildConfig("0.1.172"))).toEqual({ version: "0.1.172" });
    expect(JSON.parse(buildConfig("0.1.172", { bundle: { createUpdaterArtifacts: true } }))).toEqual({
      version: "0.1.172",
      bundle: { createUpdaterArtifacts: true },
    });
  });
});

describe("naming versions", () => {
  it("uses the build number, like the config window", () => {
    expect(buildOf("0.1.180")).toBe(180);
    expect(buildOf("v0.1.180")).toBe(180);
    expect(versionName("0.1.180")).toBe("build 180");
  });

  it("falls back to the plain version", () => {
    expect(buildOf("1.0.0-beta.1")).toBeNull();
    expect(versionName("1.0.0-beta.1")).toBe("v1.0.0-beta.1");
  });
});

describe("download progress", () => {
  it("is a whole percentage between 0 and 100", () => {
    expect(progressPercent(0, 4_000_000)).toBe(0);
    expect(progressPercent(1_999_999, 4_000_000)).toBe(49);
    expect(progressPercent(4_000_000, 4_000_000)).toBe(100);
    expect(progressPercent(5_000_000, 4_000_000)).toBe(100);
  });

  it("is unknown when the size is unknown", () => {
    expect(progressPercent(10, null)).toBeNull();
    expect(progressPercent(10, 0)).toBeNull();
  });

  it("shows megabytes with one decimal", () => {
    expect(megabytes(4_245_130)).toBe("4.2");
    expect(megabytes(-1)).toBe("0.0");
  });
});

describe("failures", () => {
  it("tell you to move the app when it cannot be replaced", () => {
    expect(failureHint("install", "Read-only file system (os error 30)")).toBe("update.error.move");
    expect(failureHint("install", "/private/var/folders/x/AppTranslocation/y: Operation not permitted")).toBe("update.error.move");
    expect(failureHint("install", "temp directory is not on the same mount point as the app")).toBe("update.error.move");
    expect(failureHint("install", "failed to move /Volumes/Companion for MultiViewer/Companion.app")).toBe("update.error.move");
  });

  it("recognise a bad signature and a missing connection", () => {
    expect(failureHint("install", "the signature verification failed")).toBe("update.error.signature");
    expect(failureHint("check", "error sending request: dns error: failed to lookup address")).toBe("update.error.network");
    expect(failureHint("check", "operation timed out")).toBe("update.error.network");
  });

  it("fall back to a general hint per step", () => {
    expect(failureHint("check", "Could not fetch a valid release JSON from the remote")).toBe("update.error.check");
    expect(failureHint("install", "something odd")).toBe("update.error.install");
  });

  it("have a text in every language", () => {
    for (const key of ["update.error.move", "update.error.signature", "update.error.network", "update.error.check", "update.error.install"]) {
      expect(en).toHaveProperty([key]);
      expect(nl).toHaveProperty([key]);
    }
  });

  it("read the message from anything thrown", () => {
    expect(errorText(new Error("boom"))).toBe("boom");
    expect(errorText("plain")).toBe("plain");
    expect(errorText({ code: 1 })).toBe('{"code":1}');
  });
});

describe("the update bar", () => {
  const shows = (phase: UpdatePhase) => barVisible(phase);

  it("stays hidden during a quiet check at startup", () => {
    expect(shows({ kind: "idle" })).toBe(false);
    expect(shows({ kind: "checking", manual: false })).toBe(false);
  });

  it("shows a check by hand, a found update and everything after it", () => {
    expect(shows({ kind: "checking", manual: true })).toBe(true);
    expect(shows({ kind: "upToDate", testFailed: false })).toBe(true);
    expect(shows({ kind: "available", version: "0.1.180", notes: "", test: false })).toBe(true);
    expect(shows({ kind: "downloading", version: "0.1.180", received: 0, total: null })).toBe(true);
    expect(shows({ kind: "restarting", version: "0.1.180" })).toBe(true);
    expect(shows({ kind: "failed", step: "install", message: "x" })).toBe(true);
  });
});

describe("test versions", () => {
  it("disappear from the bar when you switch them off; a normal version stays", () => {
    expect(stillWanted({ test: true }, true)).toBe(true);
    expect(stillWanted({ test: true }, false)).toBe(false);
    expect(stillWanted({ test: false }, false)).toBe(true);
  });
});
