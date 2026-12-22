// How big the text in a window is: it either grows and shrinks with the window,
// or it stays at one fixed size (set once for the whole app) and the window just
// shows more or less of the content. Pure, covered by textSize.test.ts.

/** The fixed text size, in px. 14 px matches the timing table of MultiViewer's Live Timing window. */
export const TEXT_SIZE_DEFAULT = 14;
export const TEXT_SIZE_MIN = 10;
export const TEXT_SIZE_MAX = 32;

/**
 * Per kind of window: true = the text follows the window size.
 * The overlays that sit on the broadcast keep following the window, as before;
 * the windows with lists and details get the fixed size, so a smaller window
 * shows less instead of everything smaller.
 * A window that is not listed here gets the fixed size.
 */
export const FOLLOWS_WINDOW_DEFAULT: Readonly<Record<string, boolean>> = {
  racecontrol: true,
  crash: true,
  sectors: true,
  radar: false,
  moments: false,
  battles: false,
  tyres: false,
  longruns: false,
  driver: false,
};

/** All "my driver" windows (driver1 .. driver4) share one setting. */
export function textKind(label: string): string {
  return /^driver\d+$/.test(label) ? "driver" : label;
}

export function followsWindow(choices: Record<string, boolean>, label: string): boolean {
  const kind = textKind(label);
  return choices[kind] ?? FOLLOWS_WINDOW_DEFAULT[kind] ?? false;
}

/** Keeps only valid choices: a short lowercase window kind and true or false. */
export function normalizeFollows(raw: unknown): Record<string, boolean> {
  const out: Record<string, boolean> = { ...FOLLOWS_WINDOW_DEFAULT };
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return out;
  let extra = 0;
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    if (typeof value !== "boolean" || !/^[a-z]{1,20}$/.test(key)) continue;
    if (!(key in out)) {
      if (extra >= 20) continue;
      extra++;
    }
    out[key] = value;
  }
  return out;
}

export function normalizeTextSize(raw: unknown): number {
  if (typeof raw !== "number" || !Number.isFinite(raw)) return TEXT_SIZE_DEFAULT;
  return Math.min(TEXT_SIZE_MAX, Math.max(TEXT_SIZE_MIN, Math.round(raw)));
}
