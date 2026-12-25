// The one list of overlay windows. The configuration window, "Show all", placing and
// the text size all read it, so a new window starts here. The Rust core needs its own
// list (windows.rs, tauri.conf.json, capabilities); windows.test.ts compares them.

/** The kinds of session a window can be useful in, in the order the labels are shown. */
export const SESSION_KINDS = ["race", "qualifying", "practice"] as const;
export type SessionKind = (typeof SESSION_KINDS)[number];

/** The parts of the list in the settings window, in order. */
export const WINDOW_GROUPS = ["track", "battles", "drivers", "replay"] as const;
export type WindowGroup = (typeof WINDOW_GROUPS)[number];

/** How many "My driver" windows there are: driver1 to driver4. */
export const DRIVER_SLOTS = 4;

type WindowInfo = {
  /** Its page in src/routes, and its label in the core (My driver has one label per slot). */
  name: string;
  /** Smallest size, in px. */
  min: { width: number; height: number };
  /** Under which heading it stands in the settings window. */
  group: WindowGroup;
  /** In which kinds of session it is worth having open (a sprint counts as a race). */
  usefulIn: readonly SessionKind[];
  /** Does the text grow with the window unless the user chooses otherwise? Fits windows on top of the broadcast. */
  textFollows?: boolean;
};

const ALL = SESSION_KINDS;

/** In the order of the settings window: per group, as the user chose it (23 Dec 2026). */
export const WINDOWS = [
  { name: "racecontrol", min: { width: 200, height: 28 }, group: "track", usefulIn: ALL, textFollows: true },
  { name: "sectors", min: { width: 160, height: 60 }, group: "track", usefulIn: ALL, textFollows: true },
  { name: "crash", min: { width: 200, height: 120 }, group: "track", usefulIn: ALL, textFollows: true },
  { name: "radar", min: { width: 280, height: 280 }, group: "track", usefulIn: ALL },
  { name: "battles", min: { width: 420, height: 120 }, group: "battles", usefulIn: ["race"] },
  { name: "pits", min: { width: 360, height: 200 }, group: "battles", usefulIn: ["race"] },
  { name: "tyres", min: { width: 420, height: 160 }, group: "battles", usefulIn: ["race", "practice"] },
  { name: "crossover", min: { width: 440, height: 200 }, group: "battles", usefulIn: ALL },
  { name: "driver", min: { width: 260, height: 280 }, group: "drivers", usefulIn: ALL },
  { name: "longruns", min: { width: 480, height: 300 }, group: "drivers", usefulIn: ["practice"] },
  { name: "quali", min: { width: 420, height: 160 }, group: "drivers", usefulIn: ["qualifying"] },
  { name: "flying", min: { width: 560, height: 130 }, group: "drivers", usefulIn: ["qualifying"] },
  { name: "potential", min: { width: 520, height: 180 }, group: "drivers", usefulIn: ["qualifying", "practice"] },
  { name: "moments", min: { width: 300, height: 220 }, group: "replay", usefulIn: ALL },
  { name: "missed", min: { width: 320, height: 60 }, group: "replay", usefulIn: ALL },
  { name: "director", min: { width: 360, height: 300 }, group: "replay", usefulIn: ALL },
] as const satisfies readonly WindowInfo[];

/** A window as the user knows it; "driver" stands for all My driver windows. */
export type WindowName = (typeof WINDOWS)[number]["name"];
export type DriverLabel = `driver${number}`;
/** A window as the core knows it. */
export type WindowLabel = Exclude<WindowName, "driver"> | DriverLabel;

const INFO = new Map<string, WindowInfo>(WINDOWS.map((w) => [w.name, w]));

export const WINDOW_NAMES: readonly WindowName[] = WINDOWS.map((w) => w.name);

export const DRIVER_LABELS: readonly DriverLabel[] = Array.from({ length: DRIVER_SLOTS }, (_, i): DriverLabel => `driver${i + 1}`);

/** Every overlay window that can be opened. */
export const WINDOW_LABELS: readonly WindowLabel[] = WINDOW_NAMES.flatMap((name): readonly WindowLabel[] => (name === "driver" ? DRIVER_LABELS : [name]));

export const usefulIn = (name: WindowName): readonly SessionKind[] => INFO.get(name)!.usefulIn;

export const groupOf = (name: WindowName): WindowGroup => INFO.get(name)!.group;

export const minSize = (name: WindowName): { width: number; height: number } => INFO.get(name)!.min;

/** Per window: does its text grow with the window by default? */
export const TEXT_FOLLOWS: Readonly<Record<string, boolean>> = Object.fromEntries(
  [...INFO.values()].map((w) => [w.name, w.textFollows ?? false]),
);
