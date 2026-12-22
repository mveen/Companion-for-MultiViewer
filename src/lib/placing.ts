// Placing mode: a window is shown, can be dragged and resized, until you lock it.
// The Rust core owns the state; these are the pure helpers around it.

/** Windows that have a placing mode (all overlay windows: one control for all). */
export const PLACEABLE = [
  "racecontrol",
  "sectors",
  "crash",
  "radar",
  "moments",
  "missed",
  "battles",
  "quali",
  "potential",
  "pits",
  "tyres",
  "longruns",
  "crossover",
  "director",
  "driver1",
  "driver2",
  "driver3",
  "driver4",
] as const;
export type Placeable = (typeof PLACEABLE)[number];

/**
 * Buttons and lists marked `data-no-unlock` are for using the window, not for
 * moving it: pressing them leaves a locked window locked.
 */
export function usesWindow(target: unknown): boolean {
  const t = target as { closest?: (selector: string) => unknown } | null;
  return typeof t?.closest === "function" && t.closest("[data-no-unlock]") !== null;
}

/** Does this mouse press unlock a window? Only the main button on a locked window. */
export function unlocksOnPress(button: number, placing: boolean): boolean {
  return button === 0 && !placing;
}

/** Is `label` in the list the core sent? Anything unexpected counts as "no". */
export function isPlacing(list: unknown, label: string): boolean {
  return Array.isArray(list) && list.includes(label);
}

/** Reads the payload of the `placing-changed` event for `label`: true, false or null (not for us). */
export function placingFromEvent(payload: unknown, label: string): boolean | null {
  if (typeof payload !== "object" || payload === null) return null;
  const p = payload as Record<string, unknown>;
  if (p.label !== label || typeof p.placing !== "boolean") return null;
  return p.placing;
}
