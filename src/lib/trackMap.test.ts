import { describe, expect, it } from "vitest";
import type { Car, Field } from "./race";
import { buildRows, type SectorOverview } from "./sectors";
import { CarsOnMap, glideMs, inkOn, layoutTrack, officialTurn, sectorAt, unplacedFlags, type Point, type TrackShape } from "./trackMap";

/** A round circuit, 1000 across, with eight equal sectors. */
const at = (part: number): Point => [500 * Math.cos(part * 2 * Math.PI), 500 * Math.sin(part * 2 * Math.PI)];
const shape: TrackShape = {
  key: 1,
  points: Array.from({ length: 160 }, (_, i) => at(i / 160)),
  sectors: Array.from({ length: 8 }, (_, i) => at(i / 8)),
  rotation: 0,
};
const rows = (flagged: SectorOverview["flagged"] = []) => buildRows({ highest: 0, total: 8, flagged });
const layout = (flagged: SectorOverview["flagged"] = [], width = 500, height = 400) => layoutTrack(shape, 0, rows(flagged), width, height, 12);
const yellow3 = [{ sector: 3, flag: "yellow" as const }];

const car = (number: string, more: Partial<Car> = {}): Car => ({
  number, tla: `T${number}`, name: "", team: "", colour: "#3671C6", position: Number(number), gap: null,
  laps: 5, inPit: false, out: false, compound: "SOFT", tyreAge: 1, history: [], gapToLeader: null, stopped: false, lastLap: null, sectors: [], ...more,
});
const field = (...cars: Car[]): Field => ({ race: true, lap: 5, totalLaps: 50, cars });
/** Cars at a part of the lap: { "1": 0.3 }. */
const positions = (time: number, places: Record<string, number>) => ({
  at: time,
  cars: Object.entries(places).map(([number, part]) => ({ number, x: at(part)[0], y: at(part)[1] })),
});

describe("layoutTrack", () => {
  it("keeps the circuit and every number inside the window", () => {
    for (const [width, height] of [[500, 400], [1000, 300], [340, 900], [140, 90]]) {
      const l = layout(yellow3, width, height);
      const places = [...l.line, ...l.sectors.flatMap((s): Point[] => (s.label ? [[s.label.x, s.label.y]] : []))];
      for (const [x, y] of places) {
        expect(x).toBeGreaterThanOrEqual(0);
        expect(x).toBeLessThanOrEqual(width);
        expect(y).toBeGreaterThanOrEqual(0);
        expect(y).toBeLessThanOrEqual(height);
      }
    }
  });

  it("puts each flag on its own sector", () => {
    const l = layout(yellow3);
    expect(l.sectors.map((s) => s.flag)).toEqual(["clear", "clear", "yellow", "clear", "clear", "clear", "clear", "clear"]);
    expect(l.starts).toEqual([0, 20, 40, 60, 80, 100, 120, 140]);
  });

  it("numbers all sectors, but in a small window only those with a flag", () => {
    expect(layout(yellow3).sectors.every((s) => s.label)).toBe(true);
    expect(layout(yellow3, 250, 200).sectors.filter((s) => s.label).map((s) => s.sector)).toEqual([3]);
  });

  it("does not put two numbers on top of each other", () => {
    const labels = layout().sectors.map((s) => s.label!);
    labels.forEach((a, i) => labels.slice(i + 1).forEach((b) => expect(Math.hypot(a.x - b.x, a.y - b.y)).toBeGreaterThan(12)));
  });

  it("has north at the top, and turns clockwise", () => {
    // From the middle of the circuit to its northern edge.
    const north = (degrees: number) => {
      const l = layoutTrack(shape, degrees, rows(), 500, 400, 12);
      const [from, to] = [l.place([0, 0]), l.place([0, 500])];
      return [to[0] - from[0], to[1] - from[1]].map((d) => Math.round(d / Math.hypot(to[0] - from[0], to[1] - from[1])) + 0);
    };
    expect([0, 90, 180, -90].map(north)).toEqual([[0, -1], [1, 0], [0, 1], [-1, 0]]);
  });

  it("lets the N of the compass point the same way as north on the map", () => {
    for (const degrees of [0, 45, -130, 180]) {
      const l = layoutTrack(shape, degrees, rows(), 500, 400, 12);
      const [from, to] = [l.place([0, 0]), l.place([0, 500])];
      expect(Math.atan2(l.compass.letter.y, l.compass.letter.x)).toBeCloseTo(Math.atan2(to[1] - from[1], to[0] - from[0]));
    }
  });

  it("keeps the compass at the top left, clear of the track and the numbers", () => {
    // A square circuit fills the corners.
    const square: TrackShape = {
      ...shape,
      points: Array.from({ length: 160 }, (_, i): Point => {
        const x = -500 + (i % 40) * 25;
        return ([[x, 500], [500, -x], [-x, -500], [-500, x]] as Point[])[Math.floor(i / 40)];
      }),
    };
    for (const [width, height] of [[500, 400], [400, 400], [250, 200], [140, 90]]) {
      for (const degrees of [0, 30, 45]) {
        const l = layoutTrack(square, degrees, rows(yellow3), width, height, Math.max(9, width / 42));
        const { x, y, radius } = l.compass;
        const size = `${width}x${height}, ${degrees}`;
        expect(x, size).toBeLessThan(width / 4);
        for (const p of l.line) expect(Math.hypot(p[0] - x, p[1] - y), size).toBeGreaterThan(radius + l.track / 2);
        for (const s of l.sectors) if (s.label) expect(Math.hypot(s.label.x - x, s.label.y - y), size).toBeGreaterThan(radius);
      }
    }
  });
});

describe("a circuit whose sectors race control numbers differently", () => {
  const renumbered: TrackShape = { ...shape, sectors: [] };
  const flags = buildRows({ highest: 21, total: 29, flagged: [{ sector: 20, flag: "yellow" }, { sector: 21, flag: "doubleYellow" }] });

  it("colours nothing, and names the sectors instead", () => {
    const l = layoutTrack(renumbered, 0, flags, 500, 400, 12);
    expect(l.sectors).toEqual([]);
    expect(l.ticks).toBe("");
    expect(l.outline).not.toContain("NaN");
    expect(unplacedFlags(renumbered, flags)).toEqual([20, 21]);
    expect(unplacedFlags(shape, rows(yellow3))).toEqual([]);
    // One sector more than the circuit data: only that one has no place.
    expect(unplacedFlags(shape, buildRows({ highest: 9, total: 8, flagged: [...yellow3, { sector: 9, flag: "yellow" }] }))).toEqual([9]);
  });

  it("still marks a car that stands still, not the ones that drive by", () => {
    const l = layoutTrack(renumbered, 0, flags, 500, 400, 12);
    const map = new CarsOnMap();
    const cars = field(car("1"), car("2"), car("3"));
    map.update(l, positions(1000, { "1": 0.1, "2": 0.3, "3": 0.5 }), cars, "mine", ["1"]);
    const later = map.update(l, positions(6000, { "1": 0.2, "2": 0.3, "3": 0.6 }), cars, "mine", ["1"]);
    expect(later.map((c) => c.tla).sort()).toEqual(["T1", "T2"]);
  });
});

describe("officialTurn", () => {
  it("turns the other way round, between -179 and 180", () => {
    expect([0, 49, 92, 280, 180, 357].map((rotation) => officialTurn({ ...shape, rotation }))).toEqual([0, -49, -92, 80, 180, 3]);
  });
});

describe("sectorAt", () => {
  it("finds the sector, also across the finish line", () => {
    // Sector 1 starts just before the line, as at Zandvoort.
    const starts = [155, 40, 90];
    expect([155, 159, 0, 39, 40, 89, 90, 154].map((i) => sectorAt(starts, 160, i))).toEqual([1, 1, 1, 1, 2, 2, 3, 3]);
  });
});

describe("CarsOnMap", () => {
  const names = (cars: { tla: string }[]) => cars.map((c) => c.tla).sort();
  const everyone = field(car("1"), car("2"), car("3"));
  // Car 2 is in sector 3 (0.25 to 0.375).
  const places = { "1": 0.05, "2": 0.3, "3": 0.8, "241": 0.5 };

  it("shows nobody, my drivers and those at a flag, or everyone the field knows", () => {
    const l = layout(yellow3);
    const p = positions(1000, places);
    expect(new CarsOnMap().update(l, p, everyone, "none", ["1"])).toEqual([]);
    expect(names(new CarsOnMap().update(l, p, everyone, "mine", ["1", "", ""]))).toEqual(["T1", "T2"]);
    const all = new CarsOnMap().update(l, p, everyone, "all", ["1"]);
    expect(names(all)).toEqual(["T1", "T2", "T3"]);
    expect(names(all.filter((c) => c.label))).toEqual(["T1", "T2"]);
    expect(names(new CarsOnMap().update(layout(), p, everyone, "mine", ["1"]))).toEqual(["T1"]);
  });

  it("leaves out a car in the pits next to a flag", () => {
    const f = field(car("1"), car("2", { inPit: true }));
    expect(names(new CarsOnMap().update(layout(yellow3), positions(1000, places), f, "mine", []))).toEqual([]);
  });

  it("shows a car that stands still one sector past the flag, but not one that drives there", () => {
    const l = layout(yellow3);
    const map = new CarsOnMap();
    const seen = [0, 2000, 4000].map((t) => names(map.update(l, positions(1000 + t, { "2": 0.39, "3": 0.39 + t / 40_000 }), everyone, "mine", [])));
    expect(seen).toEqual([[], [], ["T2"]]);
  });

  it("forgets a retired car once its flag is gone, even when a new flag comes there", () => {
    const f = field(car("2", { out: true }));
    const map = new CarsOnMap();
    const show = (t: number, flagged: SectorOverview["flagged"]) => names(map.update(layout(flagged), positions(t, { "2": 0.3 }), f, "all", ["2"]));
    expect(show(1000, yellow3)).toEqual(["T2"]);
    expect(show(11_000, [])).toEqual([]);
    expect(show(21_000, yellow3)).toEqual(["T2"]);
    for (const t of [31_000, 41_000, 51_000]) expect(show(t, [])).toEqual([]);
    expect(show(61_000, yellow3)).toEqual([]);
    // Rewound to before it was cleared.
    expect(show(2000, yellow3)).toEqual(["T2"]);
  });

  it("does not put names on top of each other, and leaves out names without room", () => {
    const cars = Array.from({ length: 20 }, (_, i) => car(String(i + 1)));
    const queue = Object.fromEntries(cars.map((c, i) => [c.number, 0.26 + i * 0.005]));
    const shown = new CarsOnMap().update(layout(yellow3), positions(1000, queue), field(...cars), "all", ["20"]);
    expect(shown).toHaveLength(20);
    const named = shown.filter((c) => c.label).map((c) => ({ tla: c.tla, x: c.x + c.label!.x, y: c.y + c.label!.y }));
    expect(named.length).toBeLessThan(20);
    expect(named.map((n) => n.tla)).toContain("T20");
    named.forEach((a, i) =>
      named.slice(i + 1).forEach((b) => expect(Math.abs(a.x - b.x) >= 36 || Math.abs(a.y - b.y) >= 18, `${a.tla} ${b.tla}`).toBe(true)),
    );
  });

  it("keeps a name on the same side while the car hardly moves", () => {
    const map = new CarsOnMap();
    const l = layout();
    const sides = Array.from({ length: 10 }, (_, i) => map.update(l, positions(1000 + i * 250, { "1": 0.1 + i * 0.001 }), everyone, "mine", ["1"])[0].label);
    expect(new Set(sides.map((s) => JSON.stringify(s))).size).toBe(1);
  });
});

describe("glideMs", () => {
  it("takes as long as the measurements lie apart, and jumps after a gap or a rewind", () => {
    expect([glideMs(null, 5000), glideMs(5000, 6000), glideMs(5000, 5050), glideMs(5000, 7500), glideMs(5000, 9000), glideMs(5000, 4000)]).toEqual([0, 1000, 200, 1500, 0, 0]);
  });
});

describe("racing numbers on the map", () => {
  const numbered = (cars: { number: string; numbered: boolean }[]) => cars.filter((c) => c.numbered).map((c) => c.number).sort();
  const cars = field(car("1"), car("2"), car("3"), car("4"));

  it("replace the dot of every car that has room, except those with a name", () => {
    const all = new CarsOnMap().update(layout(), positions(1000, { "1": 0.1, "2": 0.4, "3": 0.6, "4": 0.8 }), cars, "all", ["1"]);
    expect(numbered(all)).toEqual(["2", "3", "4"]);
  });

  it("hide no other car: close together the one in front has its number", () => {
    // About 16 px between them on a circuit of about 340 px across.
    const all = new CarsOnMap().update(layout(), positions(1000, { "2": 0.115, "3": 0.1, "4": 0.6 }), cars, "all", []);
    expect(numbered(all)).toEqual(["2", "4"]);
    // On top of each other nobody has one.
    expect(numbered(new CarsOnMap().update(layout(), positions(1000, { "2": 0.103, "3": 0.1 }), cars, "all", []))).toEqual([]);
  });

  it("do not flicker when the distance wavers around the limit", () => {
    const map = new CarsOnMap();
    // The same two cars, a little closer and further apart each time.
    const seen = Array.from({ length: 40 }, (_, i) =>
      numbered(map.update(layout(), positions(1000 + i * 250, { "2": 0.1 + 0.006 + 0.00035 * i + (i % 2) * 0.0007, "3": 0.1 }), cars, "all", [])).includes("2"),
    );
    expect(seen[0]).toBe(false);
    expect(seen.at(-1)).toBe(true);
    expect(seen.filter((now, i) => i > 0 && now !== seen[i - 1])).toHaveLength(1);
  });

  it("stay away in the pits", () => {
    const f = field(car("1", { inPit: true }), car("2"));
    expect(numbered(new CarsOnMap().update(layout(), positions(1000, { "1": 0.1, "2": 0.5 }), f, "all", []))).toEqual(["2"]);
  });
});

describe("inkOn", () => {
  it("is readable on every team colour", () => {
    expect(["#FF8000", "#27F4D2", "#B6BABD", "#E8002D", "#1868DB", "#229971", ""].map(inkOn)).toEqual(["dark", "dark", "dark", "light", "light", "dark", "light"]);
  });
});
