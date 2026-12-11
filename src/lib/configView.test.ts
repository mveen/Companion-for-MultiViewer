import { describe, expect, it } from "vitest";
import { driverSlot, profileToOpen, readProfiles, readSessionType, syncChip, tileState, tileTone } from "./configView";

describe("tileState", () => {
  const visible = { racecontrol: true, sectors: true, moments: true, crash: false };
  it("tells hidden, shown, moving and covered apart", () => {
    expect(tileState("crash", visible, [], {})).toBe("hidden");
    expect(tileState("radar", visible, [], {})).toBe("hidden");
    expect(tileState("racecontrol", visible, [], { racecontrol: true })).toBe("shown");
    expect(tileState("moments", visible, ["moments"], {})).toBe("moving");
    expect(tileState("sectors", visible, [], { sectors: false })).toBe("covered");
  });

  it("puts moving before covered: the yellow frame is what needs action first", () => {
    expect(tileState("sectors", visible, ["sectors"], { sectors: false })).toBe("moving");
  });

  it("colours only what needs the user in amber", () => {
    expect(tileTone("shown")).toBe("ok");
    expect(tileTone("hidden")).toBe("off");
    expect(tileTone("moving")).toBe("warn");
    expect(tileTone("covered")).toBe("warn");
  });
});

describe("syncChip", () => {
  it("is grey when sync is off or has no status yet", () => {
    expect(syncChip(false, "ready")).toEqual({ tone: "off", key: "sync.chip.off" });
    expect(syncChip(true, undefined)).toEqual({ tone: "off", key: "sync.chip.starting" });
  });

  it("is green only when screens actually follow", () => {
    expect(syncChip(true, "ready")).toEqual({ tone: "ok", key: "sync.chip.ready" });
    for (const state of ["offline", "noPlayers", "noLead", "alone", "paused", "failed"] as const) {
      expect(syncChip(true, state)).toEqual({ tone: "warn", key: `sync.chip.${state}` });
    }
  });
});

describe("profiles", () => {
  it("reads every profile and treats odd data as empty", () => {
    expect(readProfiles({ race: ["sectors", "driver2"], practice: "x", other: ["pits"] })).toEqual({
      practice: [],
      qualifying: [],
      race: ["sectors", "driver2"],
    });
    expect(readProfiles(null)).toEqual({ practice: [], qualifying: [], race: [] });
    expect(readProfiles({ race: ["pits", 5] }).race).toEqual(["pits"]);
  });

  it("finds the slot of a driver window", () => {
    expect(driverSlot("driver3")).toBe(3);
    expect(driverSlot("sectors")).toBeNull();
    expect(driverSlot("driverx")).toBeNull();
  });
});

describe("opening a profile by itself", () => {
  const saved = { practice: [], qualifying: ["quali"], race: ["sectors", "battles"] };
  const quali = { kind: "qualifying" as const, id: "9551|q" };

  it("reads the session type and ignores odd data", () => {
    expect(readSessionType({ kind: "race", id: "1|r" })).toEqual({ kind: "race", id: "1|r" });
    expect(readSessionType({ kind: "testing", id: "x" })).toBeNull();
    expect(readSessionType({ kind: "race", id: "" })).toBeNull();
    expect(readSessionType(null)).toBeNull();
  });

  it("opens the saved profile once per new session", () => {
    expect(profileToOpen(quali, null, true, saved)).toBe("qualifying");
    expect(profileToOpen(quali, "9551|q", true, saved)).toBeNull();
    expect(profileToOpen({ kind: "race", id: "9552|r" }, "9551|q", true, saved)).toBe("race");
  });

  it("does nothing when switched off, without a session or without a saved profile", () => {
    expect(profileToOpen(quali, null, false, saved)).toBeNull();
    expect(profileToOpen(null, null, true, saved)).toBeNull();
    expect(profileToOpen({ kind: "practice", id: "9550|p" }, null, true, saved)).toBeNull();
  });
});
