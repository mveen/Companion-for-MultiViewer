// What the configuration window shows about each overlay window and about
// screen sync, in words a user does not have to guess at. Pure, so it is
// covered by configView.test.ts.

import type { MessageKey } from "./i18n/locales/en";
import { groupOf, usefulIn, WINDOW_GROUPS, WINDOW_NAMES, type SessionKind, type WindowGroup, type WindowName } from "./windows";
import type { DataIssue, SessionType, SetupKind, SetupSummary, SyncState } from "./coreTypes";
import { everyOf } from "./everyOf";

export type { SetupSummary } from "./coreTypes";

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

/** Which windows the list shows: all, or those worth having open in one kind of session. */
export type WindowFilter = "all" | SessionKind;

export const fitsFilter = (name: WindowName, filter: WindowFilter): boolean => filter === "all" || usefulIn(name).includes(filter);

/**
 * The windows in the list, per group; empty groups are left out. An open window is
 * always there, also when it is of no use in this session: else you could not close it.
 */
export function windowGroups(filter: WindowFilter, isOpen: (name: WindowName) => boolean): { group: WindowGroup; names: WindowName[] }[] {
  return WINDOW_GROUPS.map((group) => ({
    group,
    names: WINDOW_NAMES.filter((name) => groupOf(name) === group && (fitsFilter(name, filter) || isOpen(name))),
  })).filter((g) => g.names.length > 0);
}

export type SyncChip = { tone: Tone; key: `sync.chip.${SyncState | "off" | "starting"}` };

/** The short sync status for the top of the window. */
export function syncChip(enabled: boolean, state: SyncState | undefined): SyncChip {
  if (!enabled) return { tone: "off", key: "sync.chip.off" };
  if (!state) return { tone: "off", key: "sync.chip.starting" };
  return { tone: state === "ready" ? "ok" : "warn", key: `sync.chip.${state}` };
}

/** The kinds of session a setup can open for by itself. */
export const PROFILE_KINDS = everyOf<SetupKind>()(["practice", "qualifying", "race"]);
export type ProfileKind = SetupKind;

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
        players: Array.isArray(v.players) ? v.players.filter((l): l is string => typeof l === "string") : [],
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

/** Reads what the core sends about the session: its kind and an id per session. Anything odd gives null. */
export function readSessionType(value: unknown): SessionType | null {
  const v = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  const kind = PROFILE_KINDS.find((k) => k === v.kind);
  return kind && typeof v.id === "string" && v.id ? { kind, id: v.id } : null;
}

/** Which setup was opened by itself (or `failed` to), and for which session. */
export type Handled = { id: string; name: string; failed?: true };

/**
 * What "open by itself" sees right now, so the window can say it in words:
 * - off: switched off
 * - waiting: no practice, qualifying or race session in MultiViewer (yet)
 * - open: this setup should open now
 * - opened: this setup already opened for this session (once per session)
 * - failed: it should have opened, but that went wrong (not tried again by itself)
 * - unmarked: no setup is marked for this kind of session
 * - otherScreens: setups are marked for it, but saved with other screens
 * The setup must be marked for this kind of session AND saved with the screens
 * connected now (laptop only, laptop + beamer, ...); the first one in the list wins.
 * Nothing is "used up" until a setup really opened: marking or saving one later
 * in the same session still opens it.
 */
export type AutoStatus =
  | { state: "off" | "waiting" }
  | { state: "open" | "opened" | "failed"; kind: ProfileKind; name: string }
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
  if (handled && handled.id === session.id) return { state: handled.failed ? "failed" : "opened", kind, name: handled.name };
  const marked = setups.filter((s) => s.session === kind);
  const fits = marked.find((s) => s.screensMatch);
  if (fits) return { state: "open", kind, name: fits.name };
  return { state: marked.length > 0 ? "otherScreens" : "unmarked", kind };
}

/** Reads the remembered handled session. Anything odd gives null. */
export function readHandled(text: string | null): Handled | null {
  try {
    const v = JSON.parse(text ?? "") as Record<string, unknown>;
    return typeof v?.id === "string" && typeof v.name === "string" ? { id: v.id, name: v.name, ...(v.failed === true ? { failed: true as const } : {}) } : null;
  } catch {
    return null;
  }
}

/** What MultiViewer no longer delivers as Companion expects (see contract.rs). */
export const DATA_ISSUES = everyOf<DataIssue>()([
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
  "stalled",
]);

/** Keeps only issues this version knows how to name, in a fixed order. */
export function readDataIssues(raw: unknown): DataIssue[] {
  if (!Array.isArray(raw)) return [];
  return DATA_ISSUES.filter((issue) => raw.includes(issue));
}

/**
 * The status line when MultiViewer's data is not as expected. A refused request
 * outranks missing parts: then nothing arrives at all. Data that stands still comes last,
 * because a newer Companion does not help there. Null when all is well.
 */
export function dataIssueBar(issues: readonly DataIssue[]): { title: MessageKey; detail: MessageKey; parts: MessageKey[]; updateHelps: boolean } | null {
  if (issues.length === 0) return null;
  if (issues.includes("query")) return { title: "config.data.refused", detail: "config.data.refusedDetail", parts: [], updateHelps: true };
  const missing = issues.filter((i) => i !== "stalled");
  if (missing.length === 0) return { title: "config.data.stalled", detail: "config.data.stalledDetail", parts: [], updateHelps: false };
  return { title: "config.data.title", detail: "config.data.detail", updateHelps: true, parts: missing.map((i): MessageKey => `config.data.part.${i}` as const) };
}
