// "What I missed": what happened between "step away" and "I'm back" (one key or
// button, see src-tauri/src/away.rs). Pure functions, covered by missed.test.ts.
import type { MessageKey, Params } from "./i18n/core";
import type { Moment, MomentTag } from "./race";
import type { PitStop } from "./pits";
import { segments, splitMessage, type DriverTag, type Segment } from "./rcm";

export type AwayState = "off" | "away" | "back";
export type Place = { number: string; tla: string; colour: string; position: number; out: boolean };
export type AwayStatus = {
  state: AwayState;
  /** Video time (ms since 1970) when you stepped away. */
  since: number | null;
  sinceLap: number | null;
  /** Video time when you came back. */
  until: number | null;
  untilLap: number | null;
  /** Mac clock when you stepped away and came back. */
  markedAt: number | null;
  backAt: number | null;
  before: Place[];
  after: Place[];
  /** Moments of the period, kept when you came back (rewinding does not hide them). */
  moments: Moment[];
  /** All pit stops up to coming back. */
  stops: PitStop[];
};

export const NO_AWAY: AwayStatus = {
  state: "off",
  since: null,
  sinceLap: null,
  until: null,
  untilLap: null,
  markedAt: null,
  backAt: null,
  before: [],
  after: [],
  moments: [],
  stops: [],
};

const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const str = (v: unknown): string => (typeof v === "string" ? v : "");

function places(raw: unknown): Place[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((p) => {
    if (typeof p !== "object" || p === null) return [];
    const r = p as Record<string, unknown>;
    const position = num(r.position);
    if (!str(r.number) || position === null) return [];
    return [{ number: str(r.number), tla: str(r.tla), colour: str(r.colour), position, out: r.out === true }];
  });
}

function objects(raw: unknown): Record<string, unknown>[] {
  return Array.isArray(raw) ? raw.filter((x): x is Record<string, unknown> => typeof x === "object" && x !== null) : [];
}

/** Whatever the core sent, as a status the windows can rely on. */
export function normalizeAway(raw: unknown): AwayStatus {
  if (typeof raw !== "object" || raw === null) return NO_AWAY;
  const r = raw as Record<string, unknown>;
  const state = r.state === "away" || r.state === "back" ? r.state : "off";
  return {
    state,
    since: num(r.since),
    sinceLap: num(r.sinceLap),
    until: num(r.until),
    untilLap: num(r.untilLap),
    markedAt: num(r.markedAt),
    backAt: num(r.backAt),
    before: places(r.before),
    after: places(r.after),
    moments: objects(r.moments).filter((m) => typeof m.id === "string" && num(m.at) !== null) as unknown as Moment[],
    stops: objects(r.stops).filter((p) => typeof p.id === "string" && typeof p.number === "string") as unknown as PitStop[],
  };
}

/** One line in the "missed" list: a moment (race control, stop on track, overtake) or a pit stop. */
export type MissedRow =
  | { kind: "moment"; id: string; at: number; lap: number | null; tag: MomentTag; moment: Moment }
  | { kind: "pit"; id: string; at: number; lap: number | null; tag: "pit"; stop: PitStop };

function inLaps(lap: number, status: AwayStatus): boolean {
  if (status.sinceLap === null || status.untilLap === null) return false;
  return lap >= status.sinceLap && lap <= status.untilLap;
}

/** About when a lap was driven, from the laps and times at both ends of the period. */
function lapTime(lap: number, status: AwayStatus): number {
  const { since, until, sinceLap, untilLap } = status;
  if (since === null || until === null || sinceLap === null || untilLap === null) return since ?? 0;
  const share = (lap - sinceLap) / (untilLap - sinceLap + 1);
  return since + Math.min(1, Math.max(0, share)) * (until - since);
}

/**
 * Everything between stepping away and coming back, oldest first (the order you
 * would have seen it). Empty unless you are back. Moments and stops default to the
 * ones kept when you came back.
 */
export function missedRows(
  status: AwayStatus,
  moments: readonly Moment[] = status.moments,
  stops: readonly PitStop[] = status.stops,
): MissedRow[] {
  if (status.state !== "back" || status.since === null || status.until === null) return [];
  const { since, until } = status;
  const rows: MissedRow[] = [];
  for (const m of moments) {
    if (m.at >= since && m.at <= until) rows.push({ kind: "moment", id: m.id, at: m.at, lap: m.lap, tag: m.tag, moment: m });
  }
  for (const s of stops) {
    if (s.pitLaneStart) continue;
    const inside = s.at !== null ? s.at >= since && s.at <= until : inLaps(s.lap, status);
    // Without a clock time, a stop sorts by its lap: spread evenly over the period.
    if (inside) rows.push({ kind: "pit", id: `pit|${s.id}`, at: s.at ?? lapTime(s.lap, status), lap: s.lap, tag: "pit", stop: s });
  }
  return rows.sort((a, b) => a.at - b.at || (a.lap ?? 0) - (b.lap ?? 0));
}

export type PlaceChange = {
  number: string;
  tla: string;
  colour: string;
  from: number;
  /** null: retired while you were away. */
  to: number | null;
  /** Places gained (positive) or lost (negative); null when retired. */
  delta: number | null;
  /** Made a pit stop while you were away. */
  pitted: boolean;
};

/** Who gained and who lost places; biggest change first. Cars that did not move are left out. */
export function placeChanges(status: AwayStatus, rows: readonly MissedRow[]): { gained: PlaceChange[]; lost: PlaceChange[] } {
  if (status.state !== "back") return { gained: [], lost: [] };
  const before = new Map(status.before.filter((p) => !p.out).map((p) => [p.number, p]));
  const pitted = new Set(rows.flatMap((r) => (r.kind === "pit" ? [r.stop.number] : [])));
  const gained: PlaceChange[] = [];
  const lost: PlaceChange[] = [];
  for (const now of status.after) {
    const was = before.get(now.number);
    if (!was) continue;
    const base = { number: now.number, tla: now.tla || was.tla, colour: now.colour || was.colour, from: was.position, pitted: pitted.has(now.number) };
    if (now.out) {
      lost.push({ ...base, to: null, delta: null });
      continue;
    }
    const delta = was.position - now.position;
    if (delta > 0) gained.push({ ...base, to: now.position, delta });
    if (delta < 0) lost.push({ ...base, to: now.position, delta });
  }
  gained.sort((a, b) => b.delta! - a.delta! || a.to! - b.to!);
  // Retired cars last; otherwise the biggest loss first.
  lost.sort((a, b) => Number(a.delta === null) - Number(b.delta === null) || (a.delta ?? 0) - (b.delta ?? 0) || a.from - b.from);
  return { gained, lost };
}

export type MissedSummary = {
  minutes: number;
  overtakes: number;
  stops: number;
  penalties: number;
  safetyCar: boolean;
  redFlag: boolean;
  /** Stops seen by Companion itself (a car stopped on track). */
  stopped: number;
  /** All rows, also flags and other race control messages. */
  total: number;
};

const RED_FLAG = /\bRED FLAG\b/;

export function summarise(status: AwayStatus, rows: readonly MissedRow[]): MissedSummary {
  const span = status.since !== null && status.until !== null ? status.until - status.since : 0;
  const count = (tag: MissedRow["tag"]) => rows.filter((r) => r.tag === tag).length;
  return {
    minutes: Math.max(0, Math.round(span / 60_000)),
    overtakes: count("overtake"),
    stops: count("pit"),
    penalties: count("penalty"),
    safetyCar: rows.some((r) => r.tag === "safetyCar"),
    redFlag: rows.some((r) => r.kind === "moment" && r.tag === "flag" && RED_FLAG.test(r.moment.text)),
    stopped: count("stop"),
    total: rows.length,
  };
}

/**
 * How long the "you're back" line stays over the video by itself, by the number of
 * rows: nothing happened 3 s, one to four rows 5 s, five or more 10 s. While the list
 * is open or the mouse is on it, it waits.
 */
export function autoCloseSeconds(rows: number): number {
  if (rows <= 0) return 3;
  return rows < 5 ? 5 : 10;
}
/** How long the "marked, press again when you're back" note stays. */
export const MARKED_SECONDS = 3;

/** Whether a moment just happened, so a window that opens late still shows it. */
export function isRecent(at: number | null, now: number, seconds: number): boolean {
  return at !== null && now - at >= 0 && now - at < seconds * 1000;
}

type Translate = (key: MessageKey, params?: Params) => string;

/** What a moment says, in the app's language. Every window uses this one. */
export function momentText(m: Moment, t: Translate): string {
  if (m.tag === "overtake") {
    return t("moments.overtake", { a: m.drivers[0]?.tla ?? "", b: m.drivers[1]?.tla ?? "", n: m.position ?? "" });
  }
  // Seen by Companion itself: only a stop on track says "stopped on track".
  if (m.detected && m.tag === "stop") return t("moments.stopped", { name: m.text });
  return splitMessage(m.text).join(" – ");
}

/** What a row says, in the app's language. */
export function rowText(row: MissedRow, t: Translate): string {
  if (row.kind === "pit") {
    const s = row.stop;
    if (s.pitLane === null || s.positionBefore === null || s.positionAfter === null) return t("moments.pitShort", { name: s.tla });
    const lane = `${s.official ? "" : "~"}${s.pitLane.toFixed(1)} s`;
    return t("moments.pit", { name: s.tla, lane, from: s.positionBefore, to: s.positionAfter });
  }
  return momentText(row.moment, t);
}

/** Colours each driver's three-letter name in their team colour (first match each). */
function colourNames(text: string, drivers: Pick<DriverTag, "tla" | "colour">[]): Segment[] {
  const marks: { start: number; end: number; colour: string }[] = [];
  for (const d of drivers) {
    if (!d.tla) continue;
    const match = new RegExp(`\\b${d.tla.replace(/[^A-Za-z0-9]/g, "")}\\b`).exec(text);
    if (match && !marks.some((m) => match.index < m.end && match.index + d.tla.length > m.start)) {
      marks.push({ start: match.index, end: match.index + d.tla.length, colour: d.colour });
    }
  }
  marks.sort((a, b) => a.start - b.start);
  const out: Segment[] = [];
  let at = 0;
  for (const m of marks) {
    if (m.start > at) out.push({ text: text.slice(at, m.start) });
    out.push({ text: text.slice(m.start, m.end), colour: m.colour });
    at = m.end;
  }
  if (at < text.length) out.push({ text: text.slice(at) });
  return out.length > 0 ? out : [{ text }];
}

/** A row cut into pieces for display, driver names in team colour. */
export function rowSegments(row: MissedRow, t: Translate): Segment[] {
  const text = rowText(row, t);
  if (row.kind === "pit") return colourNames(text, [row.stop]);
  if (row.tag === "overtake") return colourNames(text, row.moment.drivers);
  return segments(text, row.moment.drivers, row.tag === "served");
}

const counted = (t: Translate, key: "overtakes" | "stops" | "penalties" | "stopped" | "messages", n: number) =>
  n === 1 ? t(`missed.${key}.one`) : t(`missed.${key}`, { n });

/** What happened, counted: "6 overtakes", "3 stops", "Safety Car". */
export function missedCounts(sum: MissedSummary, t: Translate): string[] {
  const parts: string[] = [];
  if (sum.overtakes) parts.push(counted(t, "overtakes", sum.overtakes));
  if (sum.stops) parts.push(counted(t, "stops", sum.stops));
  if (sum.penalties) parts.push(counted(t, "penalties", sum.penalties));
  if (sum.stopped) parts.push(counted(t, "stopped", sum.stopped));
  if (sum.redFlag) parts.push(t("missed.redFlag"));
  if (sum.safetyCar) parts.push(t("missed.safetyCar"));
  return parts;
}

/** "6 overtakes · 3 stops · 1 penalty · Safety Car · biggest gain HAM ▲3". */
export function summaryLine(sum: MissedSummary, gained: readonly PlaceChange[], t: Translate): string {
  const parts = missedCounts(sum, t);
  const best = gained[0];
  if (best?.delta) parts.push(t("missed.biggestGain", { name: best.tla, n: best.delta }));
  if (parts.length > 0) return parts.join(" · ");
  // Only flags and other messages: say how many, not "nothing happened".
  return sum.total > 0 ? counted(t, "messages", sum.total) : t("missed.quiet");
}

/** "Away 12 min · lap 31 → 38". */
export function titleLine(status: AwayStatus, sum: MissedSummary, t: Translate): string {
  if (status.sinceLap !== null && status.untilLap !== null) {
    return t("missed.title", { minutes: sum.minutes, from: status.sinceLap, to: status.untilLap });
  }
  return t("missed.titleNoLaps", { minutes: sum.minutes });
}
