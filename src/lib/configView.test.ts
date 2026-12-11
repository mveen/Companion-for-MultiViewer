import { describe, expect, it } from "vitest";
import { driverSlot, findSetup, readSessionType, readSetups, setupToOpen, syncChip, tileState, tileTone } from "./configView";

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

describe("setups", () => {
  it("reads setups and skips odd entries", () => {
    expect(
      readSetups([
        { name: "Laptop only", session: null, windows: ["sectors", 5], screensMatch: true },
        { name: "", windows: [] },
        "x",
        { name: "TV", session: "party", windows: "x" },
      ]),
    ).toEqual([
      { name: "Laptop only", session: null, windows: ["sectors"], screensMatch: true },
      { name: "TV", session: null, windows: [], screensMatch: false },
    ]);
    expect(readSetups(null)).toEqual([]);
  });

  it("finds a setup by name whatever the letter case", () => {
    const list = readSetups([{ name: "Beamer + laptop", windows: [] }]);
    expect(findSetup(list, " beamer + LAPTOP ")?.name).toBe("Beamer + laptop");
    expect(findSetup(list, "TV")).toBeUndefined();
  });

  it("finds the slot of a driver window", () => {
    expect(driverSlot("driver3")).toBe(3);
    expect(driverSlot("sectors")).toBeNull();
    expect(driverSlot("driverx")).toBeNull();
  });
});

describe("opening a setup by itself", () => {
  const setups = readSetups([
    { name: "Beamer + laptop (Quali)", session: "qualifying", windows: ["quali"], screensMatch: false },
    { name: "TV + laptop (Quali)", session: "qualifying", windows: ["quali"], screensMatch: true },
    { name: "Laptop only", session: null, windows: ["sectors"], screensMatch: true },
    { name: "Beamer race", session: "race", windows: ["battles"], screensMatch: false },
  ]);
  const quali = { kind: "qualifying" as const, id: "9551|q" };

  it("reads the session type and ignores odd data", () => {
    expect(readSessionType({ kind: "race", id: "1|r" })).toEqual({ kind: "race", id: "1|r" });
    expect(readSessionType({ kind: "testing", id: "x" })).toBeNull();
    expect(readSessionType({ kind: "race", id: "" })).toBeNull();
    expect(readSessionType(null)).toBeNull();
  });

  it("opens the setup for this session and these screens, once per session", () => {
    expect(setupToOpen(quali, null, true, setups)).toEqual({ open: "TV + laptop (Quali)" });
    expect(setupToOpen(quali, "9551|q", true, setups)).toBeNull();
  });

  it("says so when the marked setups were made for other screens", () => {
    expect(setupToOpen({ kind: "race", id: "r" }, null, true, setups)).toEqual({ noScreens: "race" });
  });

  it("does nothing when switched off, without a session or without a marked setup", () => {
    expect(setupToOpen(quali, null, false, setups)).toBeNull();
    expect(setupToOpen(null, null, true, setups)).toBeNull();
    expect(setupToOpen({ kind: "practice", id: "p" }, null, true, setups)).toBeNull();
  });
});
