// What the configuration window shows about each overlay window and about
// screen sync, in words a user does not have to guess at. Pure, so it is
// covered by configView.test.ts.

import type { SyncState } from "./race";
import type { MessageKey } from "./i18n/locales/en";

/** Hidden; shown; shown but unlocked (yellow frame, waiting for Done); shown but other windows can cover it. */
export type TileState = "hidden" | "shown" | "moving" | "covered";

export function tileState(
  label: string,
  visible: Record<string, boolean>,
  placing: readonly string[],
  onTop: Record<string, boolean>,
): TileState {
  if (!visible[label]) return "hidden";
  if (placing.includes(label)) return "moving";
  if (onTop[label] === false) return "covered";
  return "shown";
}

/** Green when it works, amber when it needs the user, grey when switched off or still starting. */
export type Tone = "ok" | "warn" | "off";

export function tileTone(state: TileState): Tone {
  if (state === "shown") return "ok";
  if (state === "hidden") return "off";
  return "warn";
}

export type SyncChip = { tone: Tone; key: `sync.chip.${SyncState | "off" | "starting"}` };

/** The short sync status for the top of the window. */
export function syncChip(enabled: boolean, state: SyncState | undefined): SyncChip {
  if (!enabled) return { tone: "off", key: "sync.chip.off" };
  if (!state) return { tone: "off", key: "sync.chip.starting" };
  return { tone: state === "ready" ? "ok" : "warn", key: `sync.chip.${state}` };
}

/** The kinds of session a setup can open for by itself. */
export const PROFILE_KINDS = ["practice", "qualifying", "race"] as const;
export type ProfileKind = (typeof PROFILE_KINDS)[number];

/** The rows of the window list, in the order the user chose (19 Dec 2026). */
export const WINDOW_ORDER = [
  "racecontrol",
  "sectors",
  "crash",
  "battles",
  "moments",
  "pits",
  "tyres",
  "longruns",
  "driver",
  "director",
  "radar",
  "crossover",
  "missed",
  "quali",
  "potential",
] as const;
export type WindowRow = (typeof WINDOW_ORDER)[number];

/** The order the R / Q / P labels are shown in. */
export const USEFUL_ORDER = ["race", "qualifying", "practice"] as const satisfies readonly ProfileKind[];

const ALL: readonly ProfileKind[] = USEFUL_ORDER;
/** In which kinds of session each window is worth having open (a sprint counts as a race). */
export const USEFUL_IN: Record<WindowRow, readonly ProfileKind[]> = {
  racecontrol: ALL,
  sectors: ALL,
  crash: ALL,
  battles: ["race"],
  moments: ALL,
  pits: ["race"],
  tyres: ["race", "practice"],
  longruns: ALL,
  driver: ALL,
  director: ALL,
  radar: ALL,
  crossover: ALL,
  missed: ALL,
  quali: ["qualifying"],
  potential: ["qualifying", "practice"],
};

/** A saved setup as the core describes it. */
export type SetupSummary = { name: string; session: ProfileKind | null; windows: string[]; screensMatch: boolean };

/** Reads what the core sends about the setups. Odd entries are skipped. */
export function readSetups(value: unknown): SetupSummary[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    const v = (item && typeof item === "object" ? item : {}) as Record<string, unknown>;
    if (typeof v.name !== "string" || !v.name) return [];
    return [
      {
        name: v.name,
        session: PROFILE_KINDS.find((k) => k === v.session) ?? null,
        windows: Array.isArray(v.windows) ? v.windows.filter((l): l is string => typeof l === "string") : [],
        screensMatch: v.screensMatch === true,
      },
    ];
  });
}

/** Is there already a setup with this name? Letter case does not count, like in the core. */
export function findSetup(setups: readonly SetupSummary[], name: string): SetupSummary | undefined {
  const wanted = name.trim().toLowerCase();
  return setups.find((s) => s.name.toLowerCase() === wanted);
}

/** "driver2" → slot 2; other windows → null. For naming "My driver 2". */
export function driverSlot(label: string): number | null {
  const m = /^driver(\d+)$/.exec(label);
  return m ? Number(m[1]) : null;
}

export type SessionType = { kind: ProfileKind; id: string };

/** Reads what the core sends about the session: its kind and an id per session. Anything odd gives null. */
export function readSessionType(value: unknown): SessionType | null {
  const v = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  const kind = PROFILE_KINDS.find((k) => k === v.kind);
  return kind && typeof v.id === "string" && v.id ? { kind, id: v.id } : null;
}

/** Which setup was opened by itself, and for which session. */
export type Handled = { id: string; name: string };

/**
 * What "open by itself" sees right now, so the window can say it in words:
 * - off: switched off
 * - waiting: no practice, qualifying or race session in MultiViewer (yet)
 * - open: this setup should open now
 * - opened: this setup already opened for this session (once per session)
 * - unmarked: no setup is marked for this kind of session
 * - otherScreens: setups are marked for it, but saved with other screens
 * The setup must be marked for this kind of session AND saved with the screens
 * connected now (laptop only, laptop + beamer, ...); the first one in the list wins.
 * Nothing is "used up" until a setup really opened: marking or saving one later
 * in the same session still opens it.
 */
export type AutoStatus =
  | { state: "off" | "waiting" }
  | { state: "open" | "opened"; kind: ProfileKind; name: string }
  | { state: "unmarked" | "otherScreens"; kind: ProfileKind };

export function autoStatus(
  session: SessionType | null,
  handled: Handled | null,
  auto: boolean,
  setups: readonly SetupSummary[],
): AutoStatus {
  if (!auto) return { state: "off" };
  if (!session) return { state: "waiting" };
  const kind = session.kind;
  if (handled && handled.id === session.id) return { state: "opened", kind, name: handled.name };
  const marked = setups.filter((s) => s.session === kind);
  const fits = marked.find((s) => s.screensMatch);
  if (fits) return { state: "open", kind, name: fits.name };
  return { state: marked.length > 0 ? "otherScreens" : "unmarked", kind };
}

/** Reads the remembered handled session. Anything odd gives null. */
export function readHandled(text: string | null): Handled | null {
  try {
    const v = JSON.parse(text ?? "") as Record<string, unknown>;
    return typeof v?.id === "string" && typeof v.name === "string" ? { id: v.id, name: v.name } : null;
  } catch {
    return null;
  }
}

/** What MultiViewer no longer delivers as Companion expects (see contract.rs). */
export const DATA_ISSUES = [
  "query",
  "trackStatus",
  "sessionStatus",
  "sessionInfo",
  "drivers",
  "timing",
  "carData",
  "raceControl",
  "timingStats",
  "clock",
] as const;
export type DataIssue = (typeof DATA_ISSUES)[number];

/** Keeps only issues this version knows how to name, in a fixed order. */
export function readDataIssues(raw: unknown): DataIssue[] {
  if (!Array.isArray(raw)) return [];
  return DATA_ISSUES.filter((issue) => raw.includes(issue));
}

/**
 * The status line when MultiViewer's data is not as expected. A refused request
 * outranks missing parts: then nothing arrives at all. Null when all is well.
 */
export function dataIssueBar(issues: readonly DataIssue[]): { title: MessageKey; detail: MessageKey; parts: MessageKey[] } | null {
  if (issues.length === 0) return null;
  if (issues.includes("query")) return { title: "config.data.refused", detail: "config.data.refusedDetail", parts: [] };
  return { title: "config.data.title", detail: "config.data.detail", parts: issues.map((i): MessageKey => `config.data.part.${i}` as const) };
}
