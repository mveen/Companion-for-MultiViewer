// The right-click menu of every window (Reload, Always on top). The core builds
// and handles it; the page only asks for it, with texts in the chosen language.

/** Text fields keep their own menu (cut, copy, paste). */
export function keepsOwnMenu(target: unknown): boolean {
  if (typeof target !== "object" || target === null) return false;
  const t = target as { tagName?: unknown; type?: unknown; isContentEditable?: unknown };
  if (t.isContentEditable === true || t.tagName === "TEXTAREA") return true;
  return t.tagName === "INPUT" && t.type !== "checkbox" && t.type !== "radio";
}

type MenuEvent = { target: unknown; preventDefault(): void };
type Host = {
  addEventListener(type: "contextmenu", listener: (e: MenuEvent) => void, options: { capture: boolean }): void;
  removeEventListener(type: "contextmenu", listener: (e: MenuEvent) => void, options: { capture: boolean }): void;
};

/** Replaces the web view's own menu with `show`. Returns a function that undoes this. */
export function installWindowMenu(host: Host, show: () => Promise<unknown>): () => void {
  const onMenu = (event: MenuEvent) => {
    if (keepsOwnMenu(event.target)) return;
    event.preventDefault();
    void show().catch((e) => console.error("could not show the window menu", e));
  };
  // Capture phase: the radar map handles this event itself and must not swallow it.
  host.addEventListener("contextmenu", onMenu, { capture: true });
  return () => host.removeEventListener("contextmenu", onMenu, { capture: true });
}

// "Switch driver" in the right-click menu of a "my driver" window, grouped by
// team like MultiViewer's "Switch Stream".
export type DriverMenu = {
  title: string;
  /** Racing number of the driver shown now; "" = none. */
  current: string;
  groups: Array<{ team: string; cars: Array<{ number: string; text: string }> }>;
};

type MenuCar = { number: string; tla: string; name: string; team: string };

/** Teams alphabetically, drivers per team by abbreviation. Null without cars. */
export function buildDriverMenu(cars: readonly MenuCar[], current: string, title: string): DriverMenu | null {
  const teams = new Map<string, MenuCar[]>();
  for (const car of cars) {
    if (!/^\d{1,3}$/.test(car.number)) continue;
    const team = car.team.trim() || "–";
    teams.set(team, [...(teams.get(team) ?? []), car]);
  }
  if (teams.size === 0) return null;
  const groups = [...teams.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([team, list]) => ({
      team,
      cars: [...list]
        .sort((a, b) => (a.tla || a.number).localeCompare(b.tla || b.number))
        .map((c) => ({
          number: c.number,
          text: c.tla && c.name ? `${c.tla}: ${c.name}` : c.name || c.tla || `#${c.number}`,
        })),
    }));
  return { title, current, groups };
}

let driverMenuSource: (() => DriverMenu | null) | null = null;

/** A page that offers "Switch driver" registers where its menu comes from. */
export function setDriverMenu(source: (() => DriverMenu | null) | null) {
  driverMenuSource = source;
}

export function currentDriverMenu(): DriverMenu | null {
  return driverMenuSource?.() ?? null;
}

/** Racing number for a "my driver" window from the core's "driver-picked" event; null if not for this window. */
export function pickedDriver(payload: unknown, label: string): string | null {
  if (typeof payload !== "object" || payload === null) return null;
  const p = payload as { label?: unknown; number?: unknown };
  if (p.label !== label || typeof p.number !== "string" || !/^\d{1,3}$/.test(p.number)) return null;
  return p.number;
}
