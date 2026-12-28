// My driver as one line over the video: its size, and what counts as news for the bar below it.
// Pure, covered by driverLine.test.ts.
import type { DisplayMessage, Moment } from "./coreTypes";
import type { Penalty } from "./race";

export const DRIVER_VIEWS = ["panel", "line"] as const;
export type DriverView = (typeof DRIVER_VIEWS)[number];

/** A panel needs more height than the smallest size in windows.ts, which is that of the line. */
export const PANEL_MIN_HEIGHT = 280;
/** And a line more width: below this the longest texts no longer fit. */
export const LINE_MIN_WIDTH = 300;
/** The size a window gets when it changes from one into the other. */
const NEW_PANEL = { width: 310, height: 440 };
const NEW_LINE_WIDTH = 640;

/** Text size of the line, in px: the same rule as in DriverLine.svelte. */
const lineText = (width: number) => Math.min(28, Math.max(11, width * 0.018));
/** Room for the line and the bar below it. */
export const lineHeight = (width: number) => Math.ceil(lineText(width) * 6.7);

/** Is there no room for the bar below the line? Then the line shows everything on one row. */
export const isLow = (height: number) => height < lineHeight(0);

export type Area = { x: number; y: number; width: number; height: number };

/**
 * The place and size for this view, or null when the window already fits it. That is not so after choosing
 * the other view, or after opening a setup that was saved with the other view. `room`: the part of
 * the screen a window may use, if the browser tells.
 */
export function fitView(view: DriverView, now: Area, room: Area | null): Area | null {
  let size: { width: number; height: number };
  if (view === "panel") {
    if (now.height >= PANEL_MIN_HEIGHT) return null;
    size = NEW_PANEL;
  } else {
    if (now.width >= LINE_MIN_WIDTH && now.height <= lineHeight(now.width) * 2) return null;
    const width = now.height >= PANEL_MIN_HEIGHT ? Math.max(now.width, NEW_LINE_WIDTH) : Math.max(now.width, LINE_MIN_WIDTH);
    size = { width, height: lineHeight(width) };
  }
  const inRoom = room && now.x >= room.x && now.x < room.x + room.width && now.y >= room.y && now.y < room.y + room.height;
  if (!inRoom) return { x: now.x, y: now.y, ...size };
  const width = Math.min(size.width, room.width);
  const height = Math.min(size.height, room.height);
  return {
    x: Math.min(now.x, room.x + room.width - width),
    y: Math.min(now.y, room.y + room.height - height),
    width,
    height,
  };
}

/**
 * The newest overtake by or on this driver that was not in the list before. After a jump the
 * list can bring older ones: those are no news.
 */
export function newPass(before: readonly Moment[], now: readonly Moment[], number: string, lap: number | null): Moment | null {
  const known = new Set(before.map((m) => m.id));
  const fresh = now.filter(
    (m) =>
      m.tag === "overtake" &&
      !known.has(m.id) &&
      m.drivers.some((d) => d.number === number) &&
      (m.lap === null || lap === null || Math.abs(lap - m.lap) <= 1),
  );
  return fresh.length > 0 ? fresh.reduce((a, b) => (b.at >= a.at ? b : a)) : null;
}

/** The penalty this message gives to this driver, if it does. */
export function penaltyIn(message: DisplayMessage, number: string): Penalty | null {
  if (!message.drivers.some((d) => d.number === number)) return null;
  if (message.kind === "driveThroughPenalty") return { kind: "driveThrough" };
  if (message.kind === "stopGoPenalty") return { kind: "stopGo" };
  const seconds = message.kind === "timePenalty" ? /(\d+)\s*SECOND/i.exec(message.message) : null;
  return seconds ? { kind: "seconds", seconds: Number(seconds[1]) } : null;
}

/** How a gap changes per lap: "−0.3" when it shrinks. Empty when that is not known. */
export function gapChange(rate: number | undefined): string {
  if (rate === undefined) return "";
  const n = Math.abs(rate).toFixed(1);
  return n === "0.0" ? "±0.0" : `${rate > 0 ? "−" : "+"}${n}`;
}
