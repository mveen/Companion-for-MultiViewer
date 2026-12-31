import { describe, expect, it } from "vitest";
import { dataIssueBar, readDataIssues, driverSlot, findSetup, autoStatus, readHandled, readSessionType, readSetups, syncChip, tileState, windowGroups } from "./configView";
import { SESSION_KINDS, WINDOW_NAMES } from "./windows";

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
});

describe("the list of windows", () => {
  const none = () => false;
  it("shows every window once without a filter", () => {
    expect(windowGroups("all", none).flatMap((g) => g.names)).toEqual(WINDOW_NAMES);
  });

  it("keeps only what is useful in the session, without empty groups", () => {
    const names = windowGroups("qualifying", none).flatMap((g) => g.names);
    expect(names).toContain("quali");
    expect(names).not.toContain("pits");
    for (const kind of SESSION_KINDS) for (const g of windowGroups(kind, none)) expect(g.names.length).toBeGreaterThan(0);
  });

  it("keeps an open window in the list, so you can close it", () => {
    const battles = windowGroups("qualifying", (name) => name === "pits").find((g) => g.group === "battles");
    expect(battles?.names).toContain("pits");
  });
});

describe("syncChip", () => {
  it("is grey when sync is off or has no status yet", () => {
    expect(syncChip(false, "ready")).toEqual({ tone: "off", key: "sync.chip.off" });
    expect(syncChip(true, undefined)).toEqual({ tone: "off", key: "sync.chip.starting" });
  });

  it("is green only when screens actually follow", () => {
    expect(syncChip(true, "ready")).toEqual({ tone: "ok", key: "sync.chip.ready" });
    for (const state of ["offline", "noPlayers", "paused", "failed"] as const) {
      expect(syncChip(true, state)).toEqual({ tone: "warn", key: `sync.chip.${state}` });
    }
  });
});

describe("setups", () => {
  it("reads setups and skips odd entries", () => {
    expect(
      readSetups([
        { name: "Laptop only", session: null, windows: ["sectors", 5], players: ["F1 LIVE", 5], screensMatch: true },
        { name: "", windows: [] },
        "x",
        { name: "TV", session: "party", windows: "x" },
      ]),
    ).toEqual([
      { name: "Laptop only", session: null, windows: ["sectors"], players: ["F1 LIVE"], screensMatch: true },
      { name: "TV", session: null, windows: [], players: [], screensMatch: false },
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
    { name: "Beamer + laptop (Quali)", session: "qualifying", windows: ["quali"], players: [], screensMatch: false },
    { name: "TV + laptop (Quali)", session: "qualifying", windows: ["quali"], players: [], screensMatch: true },
    { name: "Laptop only", session: null, windows: ["sectors"], players: [], screensMatch: true },
    { name: "Beamer race", session: "race", windows: ["battles"], players: [], screensMatch: false },
  ]);
  const quali = { kind: "qualifying" as const, id: "9551|q" };

  it("reads the session type and ignores odd data", () => {
    expect(readSessionType({ kind: "race", id: "1|r" })).toEqual({ kind: "race", id: "1|r" });
    expect(readSessionType({ kind: "testing", id: "x" })).toBeNull();
    expect(readSessionType({ kind: "race", id: "" })).toBeNull();
    expect(readSessionType(null)).toBeNull();
  });

  it("opens the setup for this session and these screens, once per session", () => {
    expect(autoStatus(quali, null, true, setups)).toEqual({ state: "open", kind: "qualifying", name: "TV + laptop (Quali)" });
    expect(autoStatus(quali, { id: "9551|q", name: "TV + laptop (Quali)" }, true, setups)).toEqual({
      state: "opened",
      kind: "qualifying",
      name: "TV + laptop (Quali)",
    });
    // A different session (another replay) opens again.
    expect(autoStatus({ kind: "qualifying", id: "other" }, { id: "9551|q", name: "x" }, true, setups).state).toBe("open");
  });

  it("says why nothing opens", () => {
    expect(autoStatus({ kind: "race", id: "r" }, null, true, setups)).toEqual({ state: "otherScreens", kind: "race" });
    expect(autoStatus({ kind: "practice", id: "p" }, null, true, setups)).toEqual({ state: "unmarked", kind: "practice" });
    expect(autoStatus(null, null, true, setups)).toEqual({ state: "waiting" });
    expect(autoStatus(quali, null, false, setups)).toEqual({ state: "off" });
  });

  it("a setup that could not open is not called opened, nor tried again", () => {
    const failed = { id: "9551|q", name: "TV + laptop (Quali)", failed: true } as const;
    expect(autoStatus(quali, failed, true, setups)).toEqual({ state: "failed", kind: "qualifying", name: failed.name });
    expect(readHandled(JSON.stringify(failed))).toEqual(failed);
  });

  it("a setup marked later in the same session still opens", () => {
    const later = [...setups, { name: "Laptop VT", session: "practice" as const, windows: ["sectors"], players: [], screensMatch: true }];
    expect(autoStatus({ kind: "practice", id: "p" }, null, true, later)).toEqual({ state: "open", kind: "practice", name: "Laptop VT" });
  });

  it("reads the remembered session safely", () => {
    expect(readHandled(JSON.stringify({ id: "a", name: "b" }))).toEqual({ id: "a", name: "b" });
    expect(readHandled(null)).toBeNull();
    expect(readHandled("kapot")).toBeNull();
    expect(readHandled("5")).toBeNull();
  });
});

describe("data issues", () => {
  it("keeps known issues in a fixed order and drops unknown ones", () => {
    expect(readDataIssues(["timing", "drivers", "somethingNew"])).toEqual(["drivers", "timing"]);
    expect(readDataIssues(null)).toEqual([]);
    expect(readDataIssues("drivers")).toEqual([]);
  });

  it("says nothing when all is well", () => {
    expect(dataIssueBar([])).toBeNull();
  });

  it("names every missing part", () => {
    expect(dataIssueBar(["drivers", "carData"])).toEqual({
      title: "config.data.title",
      detail: "config.data.detail",
      parts: ["config.data.part.drivers", "config.data.part.carData"],
      updateHelps: true,
    });
  });

  it("says that the data stands still only when nothing is missing", () => {
    expect(dataIssueBar(["stalled"])).toEqual({ title: "config.data.stalled", detail: "config.data.stalledDetail", parts: [], updateHelps: false });
    expect(dataIssueBar(["drivers", "stalled"])?.parts).toEqual(["config.data.part.drivers"]);
  });

  it("puts a refused request first: then nothing arrives at all", () => {
    expect(dataIssueBar(["query"])?.title).toBe("config.data.refused");
  });
});
