// @ts-nocheck: a script for the terminal; the tests that use it do check it
// Makes the recordings for the tests (src-tauri/tests/fixtures): three made-up sessions of
// thirteen measurements each, in exactly the form in which MultiViewer delivers its data
// (what tools/record-session.mjs would save). Every driver, team, number, time and position
// is invented here; no real recording is needed or read.
//
// It is a small simulation: each car drives laps piece by piece, and every event (a mini
// sector, a sector, a lap, the pits) changes the timing as Formula 1 would. That is why laps,
// sectors, gaps, tyres, speeds and the clock agree with each other. It uses a fixed seed and
// only plain arithmetic, so the outcome is always the same; src/lib/recordings.test.ts
// checks that the saved files are what this script makes.
//
// Usage:   node tools/made-up-recordings.mjs           (writes the three files)
// Compare the form with a recording of your own:   node tools/compare-recordings.mjs
import fs from "node:fs";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

const YEAR = 2026;
const MEASUREMENTS = 13;

/** Random numbers that are the same everywhere (mulberry32). */
function randomFrom(seed) {
  let a = seed >>> 0;
  const next = () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  return {
    between: (low, high) => low + next() * (high - low),
    whole: (low, high) => Math.floor(low + next() * (high - low + 1)),
  };
}

// --- Invented people, teams and circuit ---

const TEAMS = {
  northwind: ["Northwind", "F27A1D"],
  harbour: ["Harbour Racing", "2F5FB3"],
  meridian: ["Meridian", "19C3A6"],
  tamarin: ["Tamarin", "D8323C"],
  kestrel: ["Kestrel GP", "7A8B99"],
  juniper: ["Juniper", "2E8B57"],
  orbit: ["Orbit Motorsport", "8E5BD0"],
  saltmarsh: ["Saltmarsh", "C9B458"],
  bluebell: ["Bluebell", "5B8CFF"],
  granite: ["Granite Works", "4D4D55"],
  lantern: ["Lantern", "FFC83D"],
};
/** Number, first name, last name, code, team; `reserve`: without a portrait, as with a stand-in. */
const DRIVERS = [
  ["7", "Alwin", "Dorsman", "DOR", "northwind"],
  ["42", "Rafe", "Quillon", "QUI", "northwind"],
  ["15", "Mattis", "Everling", "EVE", "harbour"],
  ["91", "Joren", "Falk", "FAL", "harbour", "reserve"],
  ["2", "Isidor", "Vantage", "VAN", "harbour"],
  ["28", "Cato", "Brightwell", "BRI", "meridian"],
  ["64", "Teun", "Oosting", "OOS", "meridian"],
  ["9", "Luca", "Ferrone", "FER", "tamarin"],
  ["34", "Emil", "Sandqvist", "SAN", "tamarin"],
  ["17", "Hugo", "Marchetti", "MAR", "kestrel"],
  ["58", "Nils", "Aldgate", "ALD", "kestrel"],
  ["21", "Otis", "Penrose", "PEN", "juniper"],
  ["73", "Yann", "Corvel", "COR", "juniper"],
  ["8", "Bram", "Tillworth", "TIL", "orbit"],
  ["39", "Silas", "Umber", "UMB", "orbit"],
  ["25", "Dario", "Zelnik", "ZEL", "saltmarsh"],
  ["88", "Finn", "Harrowgate", "HAR", "saltmarsh"],
  ["19", "Pim", "Jansema", "JAN", "bluebell"],
  ["51", "Kasper", "Wilde", "WIL", "bluebell"],
  ["32", "Ruben", "Lockhart", "LOC", "granite"],
  ["85", "Theo", "Ingram", "ING", "granite"],
  ["46", "Milo", "Nordahl", "NOR", "lantern"],
  ["37", "Elias", "Kovacek", "KOV", "lantern"],
];

/**
 * A circuit: per sector the time of a fast lap (ms) for each mini sector, and the speed (km/h) there.
 * The number of mini sectors is what MultiViewer needs per sector, not that of a real circuit.
 */
const LAYOUTS = {
  race: {
    times: [[3100, 3500, 3300, 3600, 3200, 3400, 3500, 3400], [2900, 3200, 3100, 3300, 3000, 3200, 3100, 3200], [2800, 3100, 3000, 2900, 3100, 3000, 3100, 3000]],
    speeds: [[288, 164, 121, 196, 243, 271, 142, 187], [232, 266, 158, 109, 174, 221, 249, 131], [168, 214, 257, 96, 149, 203, 262, 291]],
  },
  sprint: {
    times: [
      [3900, 3700, 4100, 3800, 4000, 3900, 3700, 4200],
      [3800, 4100, 3900, 4000, 3700, 4200, 3900, 4000, 3800, 4100, 3900, 3800],
      [3700, 3900, 3800, 3600, 3900, 3700, 3800, 3600],
    ],
    speeds: [
      [271, 118, 196, 288, 314, 322, 226, 154],
      [203, 247, 171, 139, 218, 262, 281, 194, 126, 177, 239, 208],
      [163, 229, 274, 301, 287, 97, 142, 218],
    ],
  },
};
/** Of a slow or fast lap, how long each mini sector takes against a fast lap. */
const PACE = { race: 1, push: 1, out: 1.24, cool: 1.32, in: 1.38 };

const MINI = { none: 0, slower: 2048, own: 2049, best: 2051, pit: 2064 };
const LINE = { stopped: 4, inPit: 16, pitOut: 32, normal: 64, noTime: 256, outLap: 512, gained: 4096, lost: 8192 };

const sum = (list) => list.reduce((a, b) => a + b, 0);
const seconds = (ms) => `${Math.floor(ms / 1000)}.${String(ms % 1000).padStart(3, "0")}`;
/** 95123 → "1:35.123". */
const lapText = (ms) => `${Math.floor(ms / 60000)}:${seconds(ms % 60000).padStart(6, "0")}`;
const gapText = (ms) => `+${seconds(ms)}`;
const utcText = (ms) => new Date(ms).toISOString().slice(0, 19);
const noFlags = () => ({ Status: 0, OverallFastest: false, PersonalFastest: false });

/** One session: the cars, what MultiViewer would show of them, and the events that change it. */
class Session {
  constructor({ kind, seed, layout, start }) {
    Object.assign(this, { kind, layout: LAYOUTS[layout], start, random: randomFrom(seed) });
    this.events = [];
    this.messages = [];
    this.best = { segments: {}, sectors: [], speeds: {}, lap: Infinity };
    this.track = { Status: "1", Message: "AllClear" };
    this.sessionStatus = "Started";
    this.cars = new Map();
    this.order = [];
  }

  /** Plans something for time `t`; events with the same time happen in the order they were planned. */
  at(t, run) {
    let low = 0;
    let high = this.events.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (this.events[middle].t <= t) low = middle + 1;
      else high = middle;
    }
    this.events.splice(low, 0, { t, run });
  }

  say(t, message) {
    this.at(t, () => this.messages.push({ Utc: utcText(t), ...message }));
  }

  addCar(number, position, { pace, stints }) {
    const race = this.kind === "race";
    const line = {
      ...(race && { GapToLeader: "", IntervalToPositionAhead: { Value: "", Catching: false } }),
      ...(this.kind === "qualifying" && {
        KnockedOut: false,
        Cutoff: true,
        BestLapTimes: [{ Value: "" }, {}, {}],
        Stats: [0, 1, 2].map(() => ({ TimeDiffToFastest: "", TimeDifftoPositionAhead: "" })),
      }),
      ...(this.kind === "practice" && { TimeDiffToFastest: "", TimeDiffToPositionAhead: "" }),
      Line: position,
      Position: String(position),
      ShowPosition: this.kind !== "qualifying",
      RacingNumber: number,
      Retired: false,
      InPit: false,
      PitOut: false,
      Stopped: false,
      Status: LINE.normal,
      Sectors: this.layout.times.map((minis) => ({ Stopped: false, Value: "", ...noFlags(), Segments: minis.map(() => ({ Status: 0 })) })),
      Speeds: Object.fromEntries(["I1", "I2", "FL", "ST"].map((k) => [k, { Value: "", ...noFlags() }])),
      BestLapTime: { Value: "" },
      LastLapTime: { Value: "", ...noFlags() },
      MVStatus: {},
    };
    const car = {
      number, line, pace, stints, listLine: position,
      app: { RacingNumber: number, Stints: [], Line: position },
      stats: {
        Line: position,
        RacingNumber: number,
        PersonalBestLapTime: { Value: "" },
        BestSectors: [0, 1, 2].map(() => ({ Value: "" })),
        BestSpeeds: Object.fromEntries(["I1", "I2", "FL", "ST"].map((k) => [k, { Value: "" }])),
      },
      best: { segments: {}, sectors: [], speeds: {}, laps: [] },
      done: -1, passed: [], drive: [], garage: [], outLap: false, movedAt: -Infinity, moved: 0,
    };
    this.cars.set(number, car);
    this.order.push(car);
    return car;
  }

  /** Lets a flag "fastest of all" go from everybody else, as F1 does. */
  onlyFastest(mine, pick) {
    for (const car of this.cars.values()) pick(car).OverallFastest = false;
    mine.OverallFastest = true;
  }

  segment(car, sector, mini, time, inPits, t) {
    const place = `${sector}.${mini}`;
    const own = car.best.segments[place] ?? Infinity;
    const all = this.best.segments[place] ?? Infinity;
    let status = inPits ? MINI.pit : MINI.slower;
    if (!inPits && time <= own) {
      status = time < all ? MINI.best : MINI.own;
      car.best.segments[place] = time;
      this.best.segments[place] = Math.min(all, time);
    }
    car.line.Sectors[sector].Segments[mini].Status = status;
    car.done += 1;
    car.passed[car.done] = t;
    // The speed trap is halfway the first sector.
    if (sector === 0 && mini === 4) this.speed(car, "ST", this.layout.speeds[0][5]);
    if (this.kind === "race") this.raceOrder(car, t);
  }

  speed(car, name, base) {
    const value = Math.round((base * this.random.between(0.97, 1.03)) / (car.crawls && name === "I2" ? 2.8 : car.slow));
    const entry = car.line.Speeds[name];
    const own = car.best.speeds[name] ?? 0;
    entry.Value = String(value);
    entry.PersonalFastest = value > own;
    entry.OverallFastest = false;
    if (value > own) {
      car.best.speeds[name] = value;
      if (value > (this.best.speeds[name] ?? 0)) {
        this.best.speeds[name] = value;
        this.onlyFastest(entry, (c) => c.line.Speeds[name]);
      }
    }
    // Sometimes a speed is not passed on, although it does count for the best of the session.
    if (car.noSpeed?.includes(name)) this.clear(entry);
    this.rank((c) => c.best.speeds[name], (c, p) => (c.stats.BestSpeeds[name] = { Value: String(c.best.speeds[name]), Position: p }), true);
  }

  /** Gives every car with a value its place among the others. */
  rank(value, give, highest = false) {
    const cars = [...this.cars.values()].filter((c) => value(c) !== undefined);
    cars.sort((a, b) => (highest ? value(b) - value(a) : value(a) - value(b)));
    cars.forEach((c, i) => give(c, i + 1));
  }

  clear(entry) {
    entry.Value = "";
    entry.OverallFastest = false;
    if (this.kind === "race") entry.PersonalFastest = false;
  }

  sector(car, sector, time, t) {
    const { Sectors, Speeds } = car.line;
    // The times of the lap before stay visible until the first sector of the new lap is done.
    if (sector === 0) [Sectors[1], Sectors[2], Speeds.I2, Speeds.FL].forEach((e) => this.clear(e));
    this.speed(car, ["I1", "I2", "FL"][sector], this.layout.speeds[sector].at(-1));
    if (time === null) return;
    const entry = Sectors[sector];
    const own = car.best.sectors[sector] ?? Infinity;
    entry.Value = seconds(time);
    entry.PersonalFastest = time < own;
    entry.OverallFastest = false;
    // The previous value follows a moment later.
    this.at(t + 3000, () => (entry.PreviousValue = seconds(time)));
    if (time >= own) return;
    car.best.sectors[sector] = time;
    if (time < (this.best.sectors[sector] ?? Infinity)) {
      this.best.sectors[sector] = time;
      this.onlyFastest(entry, (c) => c.line.Sectors[sector]);
    }
    this.rank((c) => c.best.sectors[sector], (c, p) => (c.stats.BestSectors[sector] = { Value: seconds(c.best.sectors[sector]), Position: p }));
  }

  lapDone(car, lap, time, t, pitted) {
    const { line } = car;
    line.NumberOfLapsTs = t - this.start;
    if (this.kind === "race") {
      line.NumberOfLaps = lap;
      return;
    }
    line.NumberOfLaps = pitted ? lap : lap + 1;
    const stint = car.app.Stints.at(-1);
    stint.TotalLaps += 1;
    if (time === null) return;
    line.LastLapTime = { Value: lapText(time), ...noFlags() };
    const own = Math.min(...car.best.laps.map((l) => l.time));
    if (time < (stint.fastest ?? Infinity) && time < 2 * sum(this.layout.times.flat())) {
      Object.defineProperty(stint, "fastest", { value: time, configurable: true });
      stint.LapFlags = time >= own || time > this.slowest ? 0 : time < this.best.lap ? 3 : 1;
      stint.LapTime = lapText(time);
      stint.LapNumber = lap + 1;
    }
    // Slow laps get no best time: F1 only lists laps that count.
    if (time > this.slowest || time >= own) return;
    line.LastLapTime.PersonalFastest = true;
    car.best.laps.push({ time, lap });
    if (time < this.best.lap) {
      this.best.lap = time;
      this.onlyFastest(line.LastLapTime, (c) => c.line.LastLapTime);
    }
    this.classify();
  }

  /** Laps slower than this do not count as a time (ms). */
  get slowest() {
    return Math.round(sum(this.layout.times.flat()) * 1.12);
  }

  /** Qualifying and practice: the order by best lap, then whoever has none. */
  classify() {
    const time = (car) => (car.best.laps.length ? Math.min(...car.best.laps.map((l) => l.time)) : null);
    const timed = this.order.filter((c) => time(c) !== null).sort((a, b) => time(a) - time(b));
    this.order = [...timed, ...this.order.filter((c) => time(c) === null)];
    this.order.forEach((car, i) => {
      const { line } = car;
      const own = time(car);
      line.Line = car.app.Line = car.listLine = i + 1;
      line.Position = String(i + 1);
      const first = own === null || i === 0;
      const toFastest = first ? "" : gapText(own - time(this.order[0]));
      const toAhead = first ? "" : gapText(own - time(this.order[i - 1]));
      if (this.kind === "practice") Object.assign(line, { TimeDiffToFastest: toFastest, TimeDiffToPositionAhead: toAhead });
      else {
        Object.assign(line.Stats[0], { TimeDiffToFastest: toFastest, TimeDifftoPositionAhead: toAhead });
        line.ShowPosition = own !== null;
        line.Cutoff = own === null || i >= 16;
      }
      if (own === null) return;
      const best = { Value: lapText(own), Lap: car.best.laps.find((l) => l.time === own).lap };
      line.BestLapTime = best;
      if (this.kind === "qualifying") line.BestLapTimes[0] = { ...best };
      car.stats.PersonalBestLapTime = { ...best, Position: i + 1 };
    });
  }

  /** The race: the order on the road, and the gaps at the place this car just passed. */
  raceOrder(car, t) {
    const before = this.order.map((c) => c);
    this.order.sort((a, b) => b.done - a.done || a.passed[a.done] - b.passed[b.done]);
    this.order.forEach((c, i) => {
      const moved = before.indexOf(c) - i;
      if (moved) Object.assign(c, { movedAt: t, moved });
      c.line.Line = i + 1;
      c.line.Position = String(i + 1);
      // The list of drivers follows a few seconds later.
      this.at(t + 4000, () => (c.listLine = i + 1));
    });
    const place = this.order.indexOf(car);
    const { line } = car;
    if (place === 0) {
      const lap = `LAP ${(line.NumberOfLaps ?? 0) + 1}`;
      line.GapToLeader = lap;
      line.IntervalToPositionAhead = { Value: lap, Catching: false };
      return;
    }
    const gap = t - this.order[place - 1].passed[car.done];
    line.GapToLeader = gapText(t - this.order[0].passed[car.done]);
    line.IntervalToPositionAhead = { Value: gapText(gap), Catching: gap < 1000 && gap < (car.gap ?? 0) - 60 };
    car.gap = gap;
  }

  newStint(car, t) {
    const [Compound, isNew, StartLaps] = car.stints.shift();
    car.app.Stints.push({ LapFlags: 0, Compound, New: String(isNew), TyresNotChanged: car.app.Stints.length && !isNew ? "1" : "0", TotalLaps: StartLaps, StartLaps });
    if (Compound === "SOFT" && car.stints[0]?.[0] === "UNKNOWN") this.at(t + 2000, () => this.newStint(car, t));
  }

  /**
   * Plans the laps of a car from `t` on. A lap is { kind, garage?, noFirst? }: `garage` is how long he
   * stands still after an in lap, `noFirst` that the first sector was not timed. `until`: where he
   * comes to a stop, as { lap, mini }. Returns when he is done.
   */
  drive(car, laps, t, { pace = () => 1, until = null, first = false } = {}) {
    const minis = this.layout.times.flatMap((list, sector) => list.map((time, mini) => ({ sector, mini, time })));
    let line = t; // when he crossed the finish line
    let crashed = false;
    laps.forEach((lap, n) => {
      if (crashed) return;
      const number = n + 1;
      const fromPits = lap.kind === "out";
      const toPits = lap.kind === "in";
      const began = t; // `t` itself moves on while the lap is planned
      this.at(began, () => {
        car.slow = PACE[lap.kind];
        car.outLap = fromPits;
        car.crawls = lap.crawls;
        if (this.kind === "race" && n > 0) car.noSpeed = [];
        car.line.PitOut = fromPits;
        car.line.InPit = false;
        car.line.Sectors.forEach((s) => s.Segments.forEach((g) => (g.Status = MINI.none)));
        if (fromPits && !lap.stuck) this.at(began + 6000, () => (car.line.PitOut = false));
        if (this.kind !== "race" && (fromPits || n === 0)) {
          this.newStint(car, began);
          car.line.NumberOfLaps = number;
        }
      });
      if (lap.stuck) {
        // He does not get away: the first mini sector stays "in the pits" and the car stands still.
        this.at(began, () => (car.line.Sectors[0].Segments[0].Status = MINI.pit + LINE.stopped));
        this.at(lap.stuck, () => {
          car.line.PitOut = false;
          car.line.Stopped = car.line.Sectors[0].Stopped = true;
        });
        car.garage.push({ from: t, to: Infinity, stuck: true });
        return;
      }
      // After a stop the first sector counts from somewhere in the pit lane, not from the finish line.
      let sectorStart = fromPits ? t - this.random.whole(8000, 45000) : line;
      const start = line;
      minis.some(({ sector, mini, time }, i) => {
        if (until && until.lap === number && until.mini === i) {
          car.drive.push({ from: t, to: t + 6000, index: i, slow: 3, crash: true });
          this.at(t, () => {
            car.line.IntervalToPositionAhead = { Value: "", Catching: false };
          });
          return (crashed = true);
        }
        const taken = Math.round(time * PACE[lap.kind] * car.pace * pace(t) * this.random.between(0.985, 1.015));
        car.drive.push({ from: t, to: t + taken, index: i, slow: PACE[lap.kind] * pace(t) });
        t += taken;
        const now = t;
        const inPits = (fromPits && i < 2) || (toPits && i >= minis.length - 2) || (first && n === 0 && i === 0 && this.random.between(0, 1) < 0.4);
        this.at(now, () => this.segment(car, sector, mini, taken, inPits, now));
        if (toPits && i === minis.length - 2) {
          this.at(now, () => {
            car.line.InPit = true;
            car.line.NumberOfPitStops = (car.line.NumberOfPitStops ?? 0) + 1;
          });
        }
        if (mini === this.layout.times[sector].length - 1) {
          const measured = sector === 0 && (first || lap.noFirst) && n === 0 ? null : now - sectorStart;
          this.at(now, () => this.sector(car, sector, measured, now));
          sectorStart = now;
        }
        return false;
      });
      if (crashed) return;
      const from = start;
      const now = (line = t);
      this.at(now, () => this.lapDone(car, number, n === 0 ? null : now - from, now, toPits));
      if (toPits) {
        const garage = lap.garage ?? Infinity;
        car.garage.push({ from: now, to: now + garage });
        t += garage;
      }
    });
    return t;
  }

  /** What the car itself reports: revs, speed, gear, throttle and brake. */
  channels(car, t) {
    const pick = (rpm, speed, gear, throttle, brake) => ({ 0: rpm, 2: speed, 3: gear, 4: throttle, 5: brake });
    const garage = car.garage.find((g) => t >= g.from && t < g.to);
    if (garage?.stuck) return pick(0, 0, 1, 0, 0);
    if (garage) return t < garage.from + 12000 ? pick(this.random.whole(1700, 4300), 0, 0, 0, 0) : pick(0, 0, 0, 104, 104);
    const now = car.drive.find((d) => t >= d.from && t < d.to);
    if (!now) return t < car.drive.at(-1).to + 20000 ? pick(0, 0, 0, 0, 0) : pick(0, 0, 0, 104, 104);
    if (now.crash) return pick(this.random.whole(3600, 4400), this.random.whole(4, 12), 0, 0, 0);
    const speeds = this.layout.speeds.flat();
    const here = speeds[now.index];
    const next = speeds[(now.index + 1) % speeds.length];
    const part = (t - now.from) / (now.to - now.from);
    const speed = Math.round(((here + (next - here) * part) * this.random.between(0.97, 1.03)) / now.slow);
    const gear = Math.min(8, 1 + Math.floor(speed / 40));
    const rpm = Math.round(8600 + ((speed % 40) / 40) * 3100 + this.random.between(0, 400));
    const braking = next < here - 60 && part > 0.4;
    const throttle = braking ? 0 : next > here ? 100 : this.random.whole(0, 90);
    return pick(rpm, speed, gear, throttle, braking ? 100 : 0);
  }

  lineOf(car, t) {
    const { line } = car;
    let status = this.kind === "qualifying" && !car.best.laps.length ? LINE.noTime : LINE.normal;
    if (line.InPit) status += LINE.inPit;
    if (line.PitOut) status += LINE.pitOut;
    if (line.Stopped) status += LINE.stopped;
    if (car.outLap) status += LINE.outLap;
    if (this.kind === "race" && t - car.movedAt < 8000) status += car.moved > 0 ? LINE.gained : LINE.lost;
    const { Stopped, Retired, InPit, PitOut, ShowPosition } = line;
    const MVStatus = {
      Stopped, Retired, InPit, PitOut, ShowPosition,
      KnockedOut: line.KnockedOut ?? false,
      Cutoff: line.Cutoff ?? false,
      Outlap: car.outLap && this.kind !== "race",
      TakenChequered: false,
    };
    return { ...line, Status: status, MVStatus };
  }

  /** One measurement, as MultiViewer would answer it. */
  measure(t, utc) {
    const all = [...this.cars.values()];
    const byNumber = (make) => Object.fromEntries(all.map((car) => [car.number, make(car)]));
    const race = this.kind === "race";
    const { parts } = this;
    return structuredClone({
      TrackStatus: this.track,
      SessionStatus: { Status: this.sessionStatus, Started: "Started" },
      SessionInfo: this.info,
      RaceControlMessages: { Messages: this.messages },
      DriverList: byNumber((car) => listed(car.number, car.listLine)),
      CarData: { Entries: [{ Utc: utc, Cars: byNumber((car) => ({ Channels: this.channels(car, t) })) }] },
      TimingData: {
        ...(parts && { NoEntries: parts, SessionPart: 1 }),
        Lines: byNumber((car) => this.lineOf(car, t)),
        Withheld: false,
        ...(parts && { CutOffTime: lapText(Math.round(this.best.lap * 1.07)), CutOffPercentage: "107" }),
      },
      ...(!race && {
        TimingAppData: { Lines: byNumber((car) => car.app) },
        LapCount: null,
        ExtrapolatedClock: this.clock,
        TimingStats: { Withheld: false, Lines: byNumber((car) => car.stats), SessionType: this.info.Type },
        liveTimingClock: this.liveClock,
      }),
    });
  }

  /** Plays everything that happens and measures every `step` ms from `from` on. */
  record(from, step) {
    const lines = [];
    let ms = this.random.whole(4, 14);
    for (let i = 0; i < MEASUREMENTS; i++) {
      const at = ms;
      const t = from + at + this.random.whole(0, 200);
      // The fraction has seven digits, and MultiViewer leaves out a zero at the end.
      const digits = `${String(t % 1000).padStart(3, "0")}${this.random.whole(100, 999) * 10 + (i === 9 && this.kind !== "qualifying" ? 0 : this.random.whole(1, 9))}`.replace(/0$/, "");
      this.at(t, () => lines.push(JSON.stringify({ ms: at, state: this.measure(t, `${utcText(t)}.${digits}Z`) })));
      ms += step + this.random.whole(-20, 40);
    }
    // An event can plan new ones, so always take the first that is left.
    while (lines.length < MEASUREMENTS) this.events.shift().run();
    return lines;
  }
}

const driver = (number) => DRIVERS.find((d) => d[0] === number);

/** One entry of the driver list. */
function listed(number, line) {
  const [, FirstName, LastName, Tla, team, reserve] = driver(number);
  const [TeamName, TeamColour] = TEAMS[team];
  const Reference = `${FirstName.slice(0, 3)}${LastName.slice(0, 3)}01`.toUpperCase();
  const small = Reference.toLowerCase();
  const folder = `${FirstName[0]}/${Reference}_${FirstName}_${LastName}`;
  return {
    RacingNumber: number,
    BroadcastName: `${FirstName[0]} ${LastName.toUpperCase()}`,
    FullName: `${FirstName} ${LastName.toUpperCase()}`,
    Tla,
    Line: line,
    TeamName,
    TeamColour,
    FirstName,
    LastName,
    Reference,
    ...(!reserve && { HeadshotUrl: `https://media.example.org/d_driver_fallback_image.png/content/drivers/${folder}/${small}.png.transform/1col/image.png` }),
    PublicIdRight: `common/f1/${YEAR}/${team}/${small}/${YEAR}${team}${small}right`,
  };
}

/** The invented weekend: a circuit that does not exist, with a number no real circuit has. */
function sessionInfo({ key, type, name, number, day, from, to }) {
  const date = `${YEAR}-01-${day}`;
  return {
    Meeting: {
      Key: 9901,
      Name: "Made-up Grand Prix",
      OfficialName: `FORMULA 1 CAFÉ & CO MADE-UP GRAND PRIX ${YEAR}`,
      Location: "Verzonnen-aan-Zee",
      Number: 30,
      Country: { Key: 990, Code: "MUP", Name: "Made-up Land" },
      Circuit: { Key: 9900, ShortName: "Verzonnen-aan-Zee" },
    },
    SessionStatus: "Started",
    ArchiveStatus: { Status: "Generating" },
    Key: key,
    Type: type,
    ...(number && { Number: number }),
    Name: name,
    StartDate: `${date}T${from}:00`,
    EndDate: `${date}T${to}:00`,
    GmtOffset: "02:00:00",
    Path: `${YEAR}/${YEAR}-01-11_Made-up_Grand_Prix/${date}_${name.replaceAll(" ", "_")}/`,
  };
}

const GREEN = { Category: "Flag", Flag: "OPEN", Scope: "Track", Message: "GREEN LIGHT - PIT EXIT OPEN", SubCategory: "PitExit" };
const sectorFlag = (flag, sector) => ({ Category: "Flag", Flag: flag, Scope: "Sector", Sector: sector, Message: `${flag} IN TRACK SECTOR ${sector}` });
const other = (Message, SubCategory, Flag) => ({ Category: "Other", Message, ...(SubCategory && { SubCategory }), ...(Flag && { Flag }) });
const named = (number) => `CAR ${number} (${driver(number)[3]})`;

/**
 * The first laps of a race: a start from the grid, a car that crashes in lap 1, yellow and
 * then a red flag in lap 2. `STORY` names the cars the tests use.
 */
export const STORY = { leader: "28", backmarker: "51", crashed: "39" };
function race() {
  const start = Date.UTC(YEAR, 0, 11, 13, 3, 24);
  const grid = ["28", "7", "64", "9", "15", "42", "34", "21", "17", "88", "8", "91", "73", "58", "25", "19", "46", "39", "51", "32", "85", "37"];
  const s = new Session({ kind: "race", seed: 3101, layout: "race", start });
  s.info = sessionInfo({ key: 99013, type: "Race", name: "Race", day: 11, from: "15:00", to: "17:00" });
  const yellow = start + 86000;
  const red = start + 115000;
  let behind = 0;
  grid.forEach((number, i) => {
    behind += i ? Math.round(s.random.between(220, 560)) : 0;
    const car = s.addCar(number, i + 1, { pace: 0.985 + i * 0.0014 });
    if (number === "37") car.noSpeed = ["ST"];
    const pace = (t) => (t > red ? 2.1 : t > yellow ? 1.12 : 1);
    s.drive(car, Array.from({ length: 3 }, () => ({ kind: "race" })), start + behind, {
      pace, first: true, until: number === STORY.crashed ? { lap: 1, mini: 22 } : null,
    });
  });

  // Before the start. Each message has the lap, also when there is none yet.
  const say = (t, message, Lap = 1) => s.say(t, { Lap, ...message });
  const before = (minutes, secs = 0) => start - minutes * 60000 + secs * 1000;
  say(before(52), other("AWNINGS MAY BE USED", "AwningsAllowed"));
  say(before(49), other("LOW GRIP DELTA ACTIVE", "LowGripConditions"));
  say(before(49, 4), other("LOW GRIP CONDITIONS", "LowGripConditions"));
  say(before(49, 9), other("OVERTAKE DISABLED", "OvertakeMode", "DISABLED"));
  say(before(43), GREEN);
  say(before(33), other("PIT EXIT CLOSED", "PitExit", "CLOSED"));
  const why = "FAILING TO FOLLOW RACE DIRECTORS INSTRUCTIONS";
  ["58", "9", "19", "34", "73"].forEach((number, i) => {
    say(before(27, i * 23), other(`INCIDENT INVOLVING ${named(number)} NOTED - ${why}`, "IncidentNoted"));
    say(before(22, i * 8), other(`FIA STEWARDS: INCIDENT INVOLVING ${named(number)} REVIEWED NO FURTHER INVESTIGATION - ${why}`, "IncidentNoFurtherInvestigation"));
  });
  say(before(19), other("RISK OF RAIN FOR THE F1 RACE IS 20%", "Weather"));
  say(before(12), other("NORMAL GRIP CONDITIONS", "NormalGripConditions"));
  say(before(12, 3), other("NORMAL GRIP DELTA ACTIVE", "NormalGripConditions"));
  say(before(8), other("SAFETY CAR LIGHTS ON", "SafetyCar"));
  say(before(2), other("STANDING START", "RaceStartProcedure"));
  say(start, other("RACE START"));
  say(start + 11000, other("PIT EXIT OPEN"));
  // Yellow flags on the laps to the grid: up in a few sectors, and clear again.
  for (let i = 0; i < 12; i++) {
    const t = before(32, i * 41);
    const sector = s.random.whole(2, 17);
    say(t, sectorFlag("YELLOW", sector));
    say(t + 3000, sectorFlag("DOUBLE YELLOW", sector));
    say(t + 5000, sectorFlag("DOUBLE YELLOW", sector + 1));
    say(t + 14000, sectorFlag("CLEAR", sector));
    say(t + 17000, sectorFlag("CLEAR", sector + 1));
  }
  // The crash: yellow, double yellow, red, and the first sectors clear again.
  say(start + 63000, other("OVERTAKE ENABLED", "OvertakeMode", "ENABLED"));
  say(yellow, sectorFlag("YELLOW", 16));
  say(yellow + 1000, sectorFlag("DOUBLE YELLOW", 16));
  say(yellow + 9000, sectorFlag("DOUBLE YELLOW", 15));
  say(red, { Category: "Flag", Message: "RED FLAG - RACE SUSPENDED", SubCategory: "Flag", Scope: "Track", Flag: "RED" }, 2);
  say(red + 2000, sectorFlag("CLEAR", 15), 2);
  s.at(yellow, () => (s.track = { Status: "2", Message: "Yellow" }));
  s.at(red, () => {
    s.track = { Status: "5", Message: "Red" };
    s.sessionStatus = "Aborted";
  });
  return s.record(start + 40000, 8130);
}

/** Letters for a run: Out lap, Push lap, Cool-down lap, In lap. */
const KINDS = { O: "out", P: "push", C: "cool", I: "in" };

/**
 * Plans a car so that at `moment` it is `into` ms into the last lap of `plan` (before it,
 * if that is negative).
 */
function runs(s, car, plan, moment, into, options = {}) {
  const laps = [...plan].map((letter) => ({ kind: KINDS[letter], ...(letter === "I" && { garage: options.garage ?? Math.round(s.random.between(150000, 330000)) }) }));
  if (options.noFirst) laps[0].noFirst = true;
  if (options.crawls) laps.at(-2).crawls = true;
  const fast = sum(s.layout.times.flat());
  const before = laps.slice(0, -1).reduce((t, lap) => t + fast * PACE[lap.kind] * car.pace + (lap.garage ?? 0), 0);
  const start = Math.round(moment - into - before);
  if (start < s.start) throw new Error(`Car ${car.number} would leave the pits before the session starts`);
  if (options.stuck) laps.at(-1).stuck = moment + options.stuck;
  if (options.parked) delete laps.at(-1).garage;
  // Nobody runs out of laps during the recording.
  if (!options.stuck && !options.parked) laps.push({ kind: "cool" });
  s.drive(car, laps, start);
}

/** Q1: six cars have a time, ten finish their lap during the recording, five do not, and one did not set any. */
function qualifying() {
  const start = Date.UTC(YEAR, 0, 10, 14, 0, 1);
  const moment = start + 580000;
  const s = new Session({ kind: "qualifying", seed: 1602, layout: "sprint", start });
  s.info = sessionInfo({ key: 99012, type: "Qualifying", name: "Qualifying", day: 10, from: "16:00", to: "17:00" });
  s.parts = [22, 16, 10];
  s.clock = { Utc: new Date(start + 5).toISOString(), Remaining: "00:17:59", Extrapolating: true };
  s.liveClock = { paused: false, systemTime: String(Date.UTC(YEAR, 1, 1, 12) + 345), trackTime: String(moment - 48000 + 207) };
  /** Plan, and how many ms after the first measurement the current lap ends (or how long ago it began). */
  const plans = {
    15: ["OPC", { into: 9000 }], 7: ["OPC", { into: 24000 }], 64: ["OPC", { into: 16000 }], 9: ["OPC", { into: 3000 }],
    37: ["OCCPC", { into: 13000 }], 85: ["OCCPC", { into: 29000 }],
    28: ["OPC", { left: 6000 }], 42: ["OPC", { left: 11000 }], 34: ["OPC", { left: 17000 }], 17: ["OPC", { left: 23000 }], 21: ["OPC", { left: 28000 }],
    8: ["OPC", { left: 33000 }], 88: ["OPC", { left: 39000 }], 25: ["OPC", { left: 44000 }], 19: ["OPC", { left: 50000 }], 73: ["OPC", { left: 55000 }],
    58: ["OP", { into: 26000 }], 46: ["OP", { into: 12000 }], 2: ["OP", { into: 31000 }], 39: ["OP", { into: 19000 }], 51: ["OP", { into: 3000 }],
    32: ["OIOC", { left: 34000, garage: 45000 }],
  };
  DRIVERS.filter(([number]) => plans[number]).forEach(([number], i) => {
    const [plan, { into, left, garage }] = plans[number];
    const stints = plan.includes("I") ? [["SOFT", false, 4], ["SOFT", true, 0]] : [["SOFT", true, 0]];
    const car = s.addCar(number, i + 1, { pace: 1 + ((i * 7) % 22) * 0.0012, stints });
    // F1 marks an empty last lap as "own fastest" here.
    car.line.LastLapTime.PersonalFastest = true;
    runs(s, car, plan, moment, into ?? -left, { garage, noFirst: number === "51", crawls: number === "32" });
  });
  s.say(start - 1000, GREEN);
  return s.record(moment, 5006);
}

/** The middle of a practice: cars in the pits, on out laps and on long runs, one that stands still at the pit exit. */
function practice() {
  const start = Date.UTC(YEAR, 0, 10, 10, 30, 1);
  const moment = start + 2060000;
  const s = new Session({ kind: "practice", seed: 2203, layout: "sprint", start });
  s.info = sessionInfo({ key: 99011, type: "Practice", number: 3, name: "Practice 3", day: 10, from: "12:30", to: "13:30" });
  s.clock = { Utc: new Date(start + 10).toISOString().replace("0Z", "Z"), Remaining: "00:59:59", Extrapolating: true };
  s.liveClock = { paused: false, systemTime: String(Date.UTC(YEAR, 1, 1, 13) + 278), trackTime: String(moment - 48000 + 67) };
  const soft = ["SOFT", true, 0];
  const medium = ["MEDIUM", true, 0];
  const used = (laps) => ["SOFT", false, laps];
  /** Plan, tyres, ms into the current lap at the first measurement, special cases. */
  const plans = {
    7: ["OPCPCCCCP", [medium], 41000], 42: ["OPCPI", [soft], 0, { parked: true }], 15: ["OPCCPC", [soft], 63000], 2: ["OCPCIO", [medium, soft, ["UNKNOWN", false, 0]], 30000, { stuck: 52000 }],
    28: ["OPCP", [soft], 72000], 64: ["OP", [soft], 24000], 9: ["OPCPCP", [soft], 8000], 34: ["OCCPI", [soft], 0, { parked: true }],
    17: ["OPIOPCP", [soft, used(3)], 55000], 58: ["OCCPI", [soft], 0, { parked: true }], 21: ["OPC", [soft], 88000], 73: ["OCCPI", [medium], 0, { parked: true }],
    8: ["OPCPIOC", [soft, used(5)], 35000], 39: ["OPIOPIO", [soft, used(3), used(6)], 47000], 25: ["OCPCPI", [soft], 0, { parked: true }], 88: ["OPCPIOC", [soft, used(5)], 21000, { garage: 520000 }],
    19: ["OCCPI", [soft], 0, { parked: true }], 51: ["OPCIOPC", [soft, used(4)], 94000], 32: ["OCCPI", [medium], 0, { parked: true }], 85: ["OPCPI", [soft], 0, { parked: true }],
    46: ["OPCPCP", [soft], 100000], 37: ["OPCIOC", [soft, used(4)], 60000],
  };
  DRIVERS.filter(([number]) => plans[number]).forEach(([number], i) => {
    const [plan, stints, into, options] = plans[number];
    const car = s.addCar(number, i + 1, { pace: 1 + ((i * 5) % 22) * 0.0013, stints });
    if (number === "64") car.noSpeed = ["I1", "ST"];
    // Parked cars came in some time before the recording.
    const parked = options?.parked ? Math.round(s.random.between(1.42, 2.6) * sum(s.layout.times.flat())) : into;
    runs(s, car, plan, moment, parked, options);
  });

  // A lap that was too fast to be allowed: the time goes, the tyre data keeps it.
  const tooWide = s.cars.get("73");
  s.at(moment - 90000, () => {
    const deleted = tooWide.best.laps.pop();
    const local = (t) => new Date(t + 2 * 3600000).toISOString().slice(11, 19);
    const deletedAt = moment - 90000;
    s.messages.push({ Utc: utcText(deletedAt), ...other(`${named("73")} TIME ${lapText(deleted.time)} DELETED - TRACK LIMITS AT TURN 12 LAP ${deleted.lap} ${local(deletedAt - 40000)}`, "LapTimeDeleted") });
    tooWide.best.laps.push({ time: deleted.time + 640, lap: deleted.lap });
    s.classify();
  });
  s.say(start - 1000, GREEN);
  s.say(moment - 71000, other(`${named("37")} LAP DELETED - TRACK LIMITS AT TURN 5 LAP 2 12:57:05`, "LapTimeDeleted"));
  s.say(moment - 60000, other(`${named("73")} LAP DELETED - TRACK LIMITS AT TURN 12 (NEXT LAP PIT)`, "LapTimeDeleted"));
  s.say(moment - 20000, { ...other("YELLOW IN PIT LANE", "Flag"), Scope: "PitLane", Flag: "YELLOW" });
  s.say(moment + 48000, other("PIT LANE CLEAR", "PitLaneClear"));
  return s.record(moment, 5005);
}

/** File name → what is in it (one measurement per line). */
export function recordings() {
  const text = (lines) => lines.join("\n") + "\n";
  return {
    "made-up-race.jsonl.gz": text(race()),
    "made-up-quali.jsonl.gz": text(qualifying()),
    "made-up-practice.jsonl.gz": text(practice()),
  };
}

export const FOLDER = new URL("../src-tauri/tests/fixtures/", import.meta.url);

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  fs.mkdirSync(FOLDER, { recursive: true });
  for (const [name, text] of Object.entries(recordings())) {
    const zipped = zlib.gzipSync(text, { level: 9 });
    fs.writeFileSync(new URL(name, FOLDER), zipped);
    console.log(`${name}: ${Math.round(zipped.length / 1024)} kB`);
  }
}
