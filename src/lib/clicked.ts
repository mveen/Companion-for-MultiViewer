// Clicking a driver: which "My driver" window shows him. Pure, see clicked.test.ts.
import type { DriverView } from "./driverLine";

/**
 * The slot (0 = driver1) that shows the clicked driver instead of its own, or null. None when an open
 * window has him already. Otherwise an open window without a driver, or else the first open one.
 * With a panel open the lines do not take part: a line over the video keeps its own driver.
 */
export function clickedSlot(
  clicked: string | null,
  drivers: readonly string[],
  open: readonly boolean[],
  views: readonly DriverView[] = [],
): number | null {
  const panels = open.map((o, i) => o && views[i] !== "line");
  const usable = panels.includes(true) ? panels : open;
  if (!clicked || usable.some((o, i) => o && drivers[i] === clicked)) return null;
  const empty = usable.findIndex((o, i) => o && !drivers[i]);
  const slot = empty >= 0 ? empty : usable.indexOf(true);
  return slot >= 0 ? slot : null;
}
