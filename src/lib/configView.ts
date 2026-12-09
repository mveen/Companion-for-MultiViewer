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
