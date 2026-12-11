// What the configuration window shows about each overlay window and about
// screen sync, in words a user does not have to guess at. Pure, so it is
// covered by configView.test.ts.

import type { SyncState } from "./race";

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

/** What to do for a new session: open this setup, or say that none fits these screens. */
export type AutoChoice = { open: string } | { noScreens: ProfileKind } | null;

/**
 * Which setup to open by itself, once per session: only for a session not seen
 * before and only when switched on. The setup must be marked for this kind of
 * session AND saved with the screens that are connected now (laptop only, laptop +
 * beamer, ...); the first one in the list wins.
 */
export function setupToOpen(
  session: SessionType | null,
  lastId: string | null,
  auto: boolean,
  setups: readonly SetupSummary[],
): AutoChoice {
  if (!auto || !session || session.id === lastId) return null;
  const marked = setups.filter((s) => s.session === session.kind);
  const fits = marked.find((s) => s.screensMatch);
  if (fits) return { open: fits.name };
  return marked.length > 0 ? { noScreens: session.kind } : null;
}
