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

/** The window profiles, in the order the configuration window shows them. */
export const PROFILE_KINDS = ["practice", "qualifying", "race"] as const;
export type ProfileKind = (typeof PROFILE_KINDS)[number];

/** Reads what the core sends about the profiles: per profile the window labels. Anything odd counts as empty. */
export function readProfiles(value: unknown): Record<ProfileKind, string[]> {
  const source = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  const out = {} as Record<ProfileKind, string[]>;
  for (const kind of PROFILE_KINDS) {
    const list = source[kind];
    out[kind] = Array.isArray(list) ? list.filter((l): l is string => typeof l === "string") : [];
  }
  return out;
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

/**
 * Which profile to open by itself, once per session: only for a session not seen
 * before, only when switched on, and only a profile that has been saved.
 */
export function profileToOpen(
  session: SessionType | null,
  lastId: string | null,
  auto: boolean,
  profiles: Record<ProfileKind, string[]>,
): ProfileKind | null {
  if (!auto || !session || session.id === lastId) return null;
  return profiles[session.kind].length > 0 ? session.kind : null;
}
