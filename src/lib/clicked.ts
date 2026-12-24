// Clicking a driver: which "My driver" window shows him. Pure, see clicked.test.ts.

/**
 * The slot (0 = driver1) that shows the clicked driver instead of its own, or null. None when an open
 * window has him already. Otherwise an open window without a driver, or else the first open one.
 */
export function clickedSlot(clicked: string | null, drivers: readonly string[], open: readonly boolean[]): number | null {
  if (!clicked || open.some((o, i) => o && drivers[i] === clicked)) return null;
  const empty = open.findIndex((o, i) => o && !drivers[i]);
  const slot = empty >= 0 ? empty : open.indexOf(true);
  return slot >= 0 ? slot : null;
}
