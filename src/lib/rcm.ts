// Text of a race control message: where to break the lines and what to highlight.
// Pure functions, covered by rcm.test.ts.
import type { DriverTag } from "./coreTypes";

export type { DriverTag } from "./coreTypes";

export type Tone = "red" | "orange" | "green";
export type Segment = { text: string; colour?: string; tone?: Tone };

/**
 * Removes the "FIA STEWARDS:" prefix and breaks the message at the first " - ".
 *   "FIA STEWARDS: DRIVE THROUGH PENALTY FOR CAR 43 (COL) - YELLOW FLAG INFRINGEMENT (15:10:00)"
 *   -> ["DRIVE THROUGH PENALTY FOR CAR 43 (COL)", "YELLOW FLAG INFRINGEMENT (15:10:00)"]
 * A message without " - " stays on one line.
 */
export function splitMessage(text: string): string[] {
  const clean = text.trim().replace(/^FIA STEWARDS:\s*/i, "");
  const at = clean.indexOf(" - ");
  if (at < 0) return [clean];
  const first = clean.slice(0, at).trim();
  const second = clean.slice(at + 3).trim();
  return first && second ? [first, second] : [first || second];
}

/** Words that get a colour, by kind of information. Only the first occurrence is coloured. */
export const KEYWORDS: ReadonlyArray<{ word: string; tone: Tone }> = [
  { word: "PENALTY SERVED", tone: "green" },
  { word: "DELETED", tone: "red" },
  { word: "PENALTY", tone: "red" },
  { word: "WARNING", tone: "orange" },
  { word: "INCIDENT", tone: "orange" },
  { word: "OPEN", tone: "green" },
  { word: "CLOSED", tone: "red" },
  { word: "ENABLED", tone: "green" },
  { word: "DISABLED", tone: "red" },
];

type Mark = { start: number; end: number; colour?: string; tone?: Tone };

function overlaps(marks: Mark[], start: number, end: number): boolean {
  return marks.some((m) => start < m.end && end > m.start);
}

/** Cuts one line into pieces: driver mentions in team colour, key words in red/orange/green. */
export function segments(line: string, drivers: DriverTag[], served = false): Segment[] {
  const marks: Mark[] = [];

  for (const driver of drivers) {
    const needle = `${driver.number} (${driver.tla})`;
    for (let from = line.indexOf(needle); from >= 0; from = line.indexOf(needle, from + needle.length)) {
      marks.push({ start: from, end: from + needle.length, colour: driver.colour });
    }
  }
  for (const { word, tone } of KEYWORDS) {
    // In a "penalty served" message the original penalty is not new: no red.
    if (served && word === "PENALTY") continue;
    const match = new RegExp(`\\b${word}\\b`).exec(line);
    if (match && !overlaps(marks, match.index, match.index + word.length)) {
      marks.push({ start: match.index, end: match.index + word.length, tone });
    }
  }

  marks.sort((a, b) => a.start - b.start);
  const result: Segment[] = [];
  let at = 0;
  for (const mark of marks) {
    if (mark.start > at) result.push({ text: line.slice(at, mark.start) });
    result.push({ text: line.slice(mark.start, mark.end), colour: mark.colour, tone: mark.tone });
    at = mark.end;
  }
  if (at < line.length) result.push({ text: line.slice(at) });
  return result.length > 0 ? result : [{ text: line }];
}

/** Lightens dark team colours so they stay readable on video. Invalid input gives white. */
export function readableColour(hex: string): string {
  const match = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!match) return "#ffffff";
  const n = parseInt(match[1], 16);
  const channels = [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  const brightness = (0.299 * channels[0] + 0.587 * channels[1] + 0.114 * channels[2]) / 255;
  const MIN = 0.55;
  const mix = brightness >= MIN ? 0 : (MIN - brightness) / (1 - brightness);
  return (
    "#" +
    channels
      .map((c) => Math.round(c + (255 - c) * mix).toString(16).padStart(2, "0"))
      .join("")
  );
}
