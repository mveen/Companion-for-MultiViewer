// The sector overview as the shape of the circuit: where everything goes on the map.
// Pure functions, covered by trackMap.test.ts; TrackMap.svelte draws the result.
import type { Field } from "./race";
import type { MapDrivers, SectorRow } from "./sectors";

export type Point = [x: number, y: number];
/** The circuit as the core sends it (circuits.rs), in 0.1 m, with north up. */
export type TrackShape = {
  key: number;
  /** One lap in driving direction; the last point joins the first. */
  points: Point[];
  /**
   * Where each marshal sector starts: sector 1 first. Empty if race control numbers the
   * sectors differently from MultiViewer's circuit data (circuits.rs).
   */
  sectors: Point[];
  /** Degrees the official map is turned, anticlockwise. */
  rotation: number;
};
/** Where the cars are at one moment (positions.rs); `at` is track time in ms. */
export type CarPositions = { at: number; cars: { number: string; x: number; y: number }[] };

/** Below this size (px) a circuit is unreadable: the window shows the blocks. */
export const MAP_MIN = { width: 140, height: 90 };
/** Size of the whole window in which the circuit reads well, with all sector numbers. */
export const MAP_WINDOW = { width: 360, height: 300 };
/** Narrower than this, only the sectors with a flag get their number. */
const NUMBERS_MIN = { width: 330, height: 200 };

const distance2 = (a: Point, b: Point) => (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2;

/** To the window: turned clockwise by `degrees`; 0 = north at the top. */
function turn([x, y]: Point, degrees: number): Point {
  const a = (-degrees * Math.PI) / 180;
  // On screen y runs down, on the circuit up.
  return [x * Math.cos(a) - y * Math.sin(a), -(x * Math.sin(a) + y * Math.cos(a))];
}

/** Any number of degrees as -179 to 180. */
export function wrapDegrees(degrees: number): number {
  const d = ((Math.round(degrees) % 360) + 360) % 360;
  return d > 180 ? d - 360 : d;
}

/** How far to turn the map clockwise to get the official map. */
export const officialTurn = (shape: TrackShape): number => wrapDegrees(-shape.rotation);

function nearest(points: Point[], to: Point): number {
  let best = 0;
  let least = Infinity;
  points.forEach((p, i) => {
    const d = distance2(p, to);
    if (d < least) [best, least] = [i, d];
  });
  return best;
}

/** The sector at a point of the lap; `starts` holds the point where each sector begins. */
export function sectorAt(starts: number[], points: number, index: number): number {
  let best = 1;
  let least = Infinity;
  starts.forEach((start, i) => {
    const past = (index - start + points) % points;
    if (past < least) [best, least] = [i + 1, past];
  });
  return best;
}

/** Sectors with a flag that have no place on the map: the window names them instead. */
export function unplacedFlags(shape: TrackShape, rows: SectorRow[]): number[] {
  return rows.filter((r) => r.flag !== "clear" && r.sector > shape.sectors.length).map((r) => r.sector);
}

type Label = { x: number; y: number };
export type MapSector = { sector: number; flag: SectorRow["flag"]; path: string; label: Label | null };
export type TrackLayout = {
  /** The whole lap as an SVG path. */
  outline: string;
  sectors: MapSector[];
  /** There is a flag in a sector without a place on the map. */
  flagElsewhere: boolean;
  /** Short lines across the track where a sector starts, and the start/finish line. */
  ticks: string;
  finish: string;
  /** The compass rose at the top left: its middle, the radius of the ring and where the N goes. */
  compass: { x: number; y: number; radius: number; letter: Label };
  /** Width of the track and size of the text, in px. */
  track: number;
  text: number;
  line: Point[];
  starts: number[];
  size: { width: number; height: number };
  /** From circuit coordinates to the window. */
  place: (p: Point) => Point;
};

const px = (n: number) => n.toFixed(1);
const path = (points: Point[]) => `M${points.map((p) => `${px(p[0])},${px(p[1])}`).join("L")}`;

type Box = { x: number; y: number; w: number; h: number };
const overlap = (a: Box, b: Box) => Math.abs(a.x - b.x) < a.w + b.w && Math.abs(a.y - b.y) < a.h + b.h;

/** How many points of the track run under a box (half sizes), with some room around it. */
function covers(line: Point[], box: Box, room: number): number {
  let n = 0;
  for (const p of line) if (Math.abs(p[0] - box.x) < box.w + room && Math.abs(p[1] - box.y) < box.h + room) n++;
  return n;
}

/** The compass rose in the top left corner, and the room it takes. */
function compassAt(degrees: number, width: number, height: number, text: number) {
  const radius = Math.min(text * 0.95, width / 14, height / 9);
  const letter = radius * 0.95;
  const half = radius + letter * 1.15;
  const middle = half + text * 0.3;
  const [x, y] = turn([0, 1], degrees);
  const away = radius + letter * 0.6;
  return {
    rose: { x: middle, y: middle, radius, letter: { x: x * away, y: y * away } },
    box: { x: middle, y: middle, w: half, h: half },
  };
}

/** Fits the circuit in the window, turned clockwise by `degrees`. `text` is the size of the numbers in px. */
export function layoutTrack(shape: TrackShape, degrees: number, rows: SectorRow[], width: number, height: number, text: number): TrackLayout {
  const turned = shape.points.map((p) => turn(p, degrees));
  const xs = turned.map((p) => p[0]);
  const ys = turned.map((p) => p[1]);
  const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const track = Math.max(4, Math.min(width / 75, height / 45, 18));
  // Room for the numbers around the circuit, but never more than a fifth on each side.
  const [padX, padY] = [Math.min(text * 2.6, width / 5), Math.min(text * 2.4, height / 5)];
  const room = Math.min((width - 2 * padX) / Math.max(1, right - left), (height - 2 * padY) / Math.max(1, bottom - top));
  const compass = compassAt(degrees, width, height, text);
  // In the middle; if the track then runs under the compass, move away from it, or shrink a little.
  let fit = (p: Point): Point => p;
  let line: Point[] = [];
  search: for (const share of [1, 0.94, 0.88, 0.82, 0.76, 0.7]) {
    const scale = room * share;
    const spare = [width / 2 - padX - (scale * (right - left)) / 2, height / 2 - padY - (scale * (bottom - top)) / 2];
    for (const [sx, sy] of [[0, 0], [0.5, 0], [0, 0.5], [1, 0], [0, 1], [1, 1]]) {
      const dx = width / 2 + sx * spare[0] - (scale * (left + right)) / 2;
      const dy = height / 2 + sy * spare[1] - (scale * (top + bottom)) / 2;
      fit = (p) => [p[0] * scale + dx, p[1] * scale + dy];
      line = turned.map(fit);
      if (covers(line, compass.box, track / 2 + 3) === 0) break search;
    }
  }
  const n = line.length;
  const starts = shape.sectors.map((p) => nearest(shape.points, p));

  /** At a right angle to the track. */
  const across = (i: number): Point => {
    const [a, b] = [line[(i + n - 2) % n], line[(i + 2) % n]];
    const length = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    return [-(b[1] - a[1]) / length, (b[0] - a[0]) / length];
  };
  const tick = (i: number, half: number) => {
    const [p, o] = [line[i], across(i)];
    return path([[p[0] - o[0] * half, p[1] - o[1] * half], [p[0] + o[0] * half, p[1] + o[1] * half]]);
  };

  const all = width >= NUMBERS_MIN.width && height >= NUMBERS_MIN.height;
  const half = { w: text * 0.95, h: text * 0.8 };
  const taken: Box[] = [compass.box];
  /** A free place next to the sector, preferably close to its middle. */
  const label = (from: number, length: number): Label => {
    let best = { x: 0, y: 0, cost: Infinity };
    for (const along of [0.5, 0.35, 0.65, 0.2, 0.8, 0.05, 0.95]) {
      const i = (from + Math.round(length * along)) % n;
      const o = across(i);
      for (const side of [1, -1]) {
        for (const far of [1.15, 1.6, 2.1, 2.8, 3.8, 4.8]) {
          const d = (track / 2 + text * far) * side;
          const box = { x: line[i][0] + o[0] * d, y: line[i][1] + o[1] * d, ...half };
          if (box.x < half.w || box.x > width - half.w || box.y < half.h || box.y > height - half.h) continue;
          let cost = far * 8 + Math.abs(along - 0.5) * 20;
          if (covers(line, box, track / 2 + 3) > 0) cost += 200;
          for (const other of taken) if (overlap(box, { ...other, w: other.w + 3 })) cost += 300; // worse than on the track: two numbers on top of each other
          if (cost < best.cost) best = { x: box.x, y: box.y, cost };
        }
      }
    }
    if (best.cost === Infinity) best = { ...best, x: line[from][0], y: line[from][1] };
    taken.push({ x: best.x, y: best.y, ...half });
    return { x: best.x, y: best.y };
  };

  const flagOf = new Map(rows.map((r) => [r.sector, r.flag]));
  const sectors = starts.map((from, i): MapSector & { from: number; length: number } => {
    const length = (starts[(i + 1) % starts.length] - from + n) % n;
    const points = Array.from({ length: length + 1 }, (_, k) => line[(from + k) % n]);
    return { sector: i + 1, flag: flagOf.get(i + 1) ?? "clear", path: path(points), label: null, from, length };
  });
  // The sectors with a flag choose their place first.
  for (const s of [...sectors].sort((a, b) => Number(b.flag !== "clear") - Number(a.flag !== "clear"))) {
    if (all || s.flag !== "clear") s.label = label(s.from, s.length);
  }

  return {
    outline: `${path(line)}Z`,
    sectors: sectors.map(({ sector, flag, path, label }) => ({ sector, flag, path, label })),
    flagElsewhere: unplacedFlags(shape, rows).length > 0,
    ticks: starts.map((i) => tick(i, track / 2 + 2)).join(""),
    finish: tick(0, track / 2 + 3),
    compass: compass.rose,
    track,
    text,
    line,
    starts,
    size: { width, height },
    place: (p) => fit(turn(p, degrees)),
  };
}

export type MapCar = {
  number: string;
  tla: string;
  colour: string;
  x: number;
  y: number;
  inPit: boolean;
  /** Larger, with a white edge: one of the user's drivers, or a car in a sector with a flag. */
  marked: boolean;
  /** Where the name goes, measured from the car; null = no room or no name. */
  label: Label | null;
  /** Shows its racing number instead of a dot: no name, and room for it. */
  numbered: boolean;
};

/** A car that has not moved for this long (ms) is standing still. */
const STANDING_MS = 4000;
/** Less than this (0.1 m) is not moving: the measurement itself wavers a little. */
const WAVER = 20;
/** A retired car away from any flag for this long (ms) has been cleared away. */
const CLEARED_MS = 30_000;
/** Around the car, first close by and then further away. */
const AROUND: Point[] = [[0, -1], [0, 1], [1, 0], [-1, 0], [0.8, -0.8], [0.8, 0.8], [-0.8, -0.8], [-0.8, 0.8]];
const PLACES = [1, 1.8].flatMap((far) => AROUND.map(([x, y]) => ({ x: x * far, y: y * far, cost: (far - 1) * 25 })));

/** The plate with the racing number of a car without a name: half its size, for text of `text` px. */
export function plateSize(number: string, text: number): { w: number; h: number } {
  return { w: text * (number.length > 1 ? 0.86 : 0.66), h: text * 0.66 };
}
/** Size of those numbers: --size-small in theme.css. */
export const numberText = (text: number) => Math.min(text, Math.max(11, text * 0.85));
/** A number that is already there may come this close (px) before it goes, so that it does not flicker. */
const KEEP = 2;

type Seen = { x: number; y: number; movedAt: number; nearFlagAt: number; cleared: boolean; direction: number; numbered: boolean };

/**
 * Which cars the map shows, and where their names go. Remembers what the data does not
 * say: whether a car stands still, whether a retired car has been cleared away (its
 * position keeps coming), which side its name was on and whether it had its number, so
 * that names do not jump and numbers do not flicker.
 */
export class CarsOnMap {
  #seen = new Map<string, Seen>();
  #at = 0;

  update(layout: TrackLayout, positions: CarPositions, field: Field, show: MapDrivers, mine: string[]): MapCar[] {
    // Rewound, or a jump: what a car did before says nothing now.
    if (positions.at < this.#at || positions.at - this.#at > CLEARED_MS) this.#seen.clear();
    this.#at = positions.at;
    if (show === "none") return [];

    const flagged = new Set(layout.sectors.filter((s) => s.flag !== "clear").map((s) => s.sector));
    const count = layout.sectors.length;
    const known = new Map(field.cars.map((c) => [c.number, c]));
    const found: (MapCar & { rank: number; seen: Seen })[] = [];
    for (const { number, x, y } of positions.cars) {
      const car = known.get(number);
      if (!car) continue; // The safety car, or a car MultiViewer does not list (yet).
      const at = layout.place([x, y]);
      const sector = sectorAt(layout.starts, layout.line.length, nearest(layout.line, at));
      const seen = this.#seen.get(number) ?? { x, y, movedAt: positions.at, nearFlagAt: positions.at, cleared: false, direction: 0, numbered: false };
      this.#seen.set(number, seen);
      if (Math.hypot(x - seen.x, y - seen.y) > WAVER) Object.assign(seen, { x, y, movedAt: positions.at });
      const standing = car.out || positions.at - seen.movedAt >= STANDING_MS;
      // Race control often waves the flag one sector before or after a car that stands still.
      const next = [sector, (sector % count) + 1, ((sector + count - 2) % count) + 1];
      // Of a flag without a place we only know that a car that stands still may be the reason.
      const near = !car.inPit && (standing ? layout.flagElsewhere || next.some((s) => flagged.has(s)) : flagged.has(sector));
      if (near) seen.nearFlagAt = positions.at;
      if (!car.out) seen.cleared = false;
      else if (positions.at - seen.nearFlagAt >= CLEARED_MS) seen.cleared = true;
      if (car.out && (seen.cleared || !near)) continue;
      const own = mine.includes(number);
      if (show === "mine" && !own && !near) continue;
      found.push({
        number,
        tla: car.tla,
        colour: car.colour,
        x: at[0],
        y: at[1],
        inPit: car.inPit,
        marked: own || near,
        label: null,
        numbered: false,
        rank: own ? 0 : standing ? 1 : 1 + car.position,
        seen,
      });
    }

    // Names: first the user's drivers, then cars that stand still, then by position.
    const { track, text, size } = layout;
    const half = { w: text * 1.5, h: text * 0.75 };
    const { x, y, radius } = layout.compass;
    const rose = { x, y, w: radius * 2.1, h: radius * 2.1 };
    const taken: Box[] = [rose, ...layout.sectors.flatMap((s) => (s.label && s.flag !== "clear" ? [{ ...s.label, w: text * 0.95, h: text * 0.8 }] : []))];
    for (const car of found.filter((c) => c.marked).sort((a, b) => a.rank - b.rank)) {
      let best = { direction: -1, x: 0, y: 0, cost: 100 };
      PLACES.forEach((place, direction) => {
        const x = place.x * (track + half.w + text * 0.3);
        const y = place.y * (track + half.h + text * 0.5);
        const box = { x: car.x + x, y: car.y + y, ...half };
        if (box.x < half.w || box.x > size.width - half.w || box.y < half.h || box.y > size.height - half.h) return;
        let cost = place.cost + Math.min(60, covers(layout.line, box, track / 2) * 4) - (direction === car.seen.direction ? 25 : 0);
        if (taken.some((other) => overlap(box, other))) cost += 200;
        for (const other of found) if (other !== car && overlap(box, { x: other.x, y: other.y, w: track, h: track })) cost += 10;
        if (cost < best.cost) best = { direction, x, y, cost };
      });
      if (best.direction < 0) continue;
      car.seen.direction = best.direction;
      car.label = { x: best.x, y: best.y };
      taken.push({ x: car.x + best.x, y: car.y + best.y, ...half });
    }
    // The other cars show their racing number if it hides no other car, name or flag number. The
    // numbers that are there go first, then by position. In the pits cars stand too close together.
    const plates: Box[] = [];
    const wanting = found.filter((c) => !c.label && !c.inPit).sort((a, b) => Number(b.seen.numbered) - Number(a.seen.numbered) || a.rank - b.rank);
    for (const car of wanting) {
      const { w, h } = plateSize(car.number, numberText(text));
      const slack = car.seen.numbered ? -KEEP : 0;
      const box = { x: car.x, y: car.y, w: w + slack, h: h + slack };
      const hides = found.some((o) => o !== car && overlap(box, { x: o.x, y: o.y, w: track * (o.marked ? 0.95 : 0), h: track * (o.marked ? 0.95 : 0) }));
      car.numbered = !hides && ![...taken, ...plates].some((other) => overlap(box, other));
      if (car.numbered) plates.push({ x: car.x, y: car.y, w, h });
    }
    for (const car of found) car.seen.numbered = car.numbered;
    // The marked cars on top, and dots above the numbers next to them.
    return found
      .sort((a, b) => Number(a.marked) - Number(b.marked) || Number(b.numbered) - Number(a.numbered) || a.number.localeCompare(b.number))
      .map(({ rank: _rank, seen: _seen, ...car }) => car);
  }
}

/** How long the cars glide to their new place (ms): as long as the measurements lie apart; after a jump at once. */
export function glideMs(before: number | null, now: number): number {
  const passed = before === null ? 0 : now - before;
  return passed > 0 && passed <= 3000 ? Math.min(1500, Math.max(200, passed)) : 0;
}

/** How light --ink is, plus 0.05: the way WCAG counts contrast. */
const INK_LIGHT = 0.0621;

/** Dark or white text on a team colour: whichever stands out more (contrast as in WCAG). */
export function inkOn(colour: string): "dark" | "light" {
  const hex = /^#?([0-9a-f]{6})$/i.exec(colour)?.[1];
  if (!hex) return "light";
  const [r, g, b] = [0, 2, 4].map((i) => {
    const v = parseInt(hex.slice(i, i + 2), 16) / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  });
  const light = 0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05;
  return light / INK_LIGHT > 1.05 / light ? "dark" : "light";
}

