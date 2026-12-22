// "Show all", "Arrange" / "Done" (lock) and "Hide all" in the configuration window. They use the
// same core commands as the buttons per window, one window at a time. Without
// Tauri, so this is covered by unit tests.

import { WINDOW_LABELS, type WindowLabel } from "./windows";

export type BulkAction = "open" | "arrange" | "lock" | "close";

export interface WindowState {
  visible: Record<string, boolean>;
  placing: readonly string[];
}

export type Invoke = (command: string, args: Record<string, unknown>) => Promise<unknown>;

/** The windows this action would change. Empty means there is nothing to do. */
export function bulkTargets(action: BulkAction, state: WindowState, skip: readonly string[] = []): WindowLabel[] {
  return WINDOW_LABELS.filter((label) => {
    // "Show all" leaves out windows with nothing to show (a driver window without a driver).
    if (action === "open") return !state.visible[label] && !skip.includes(label);
    if (action === "arrange") return state.visible[label] === true && !state.placing.includes(label);
    if (action === "lock") return state.placing.includes(label);
    return state.visible[label] === true;
  });
}

/**
 * Runs the action. One window that fails does not stop the others; the returned
 * list holds the error messages (empty when everything worked).
 */
export async function runBulk(
  action: BulkAction,
  state: WindowState,
  invoke: Invoke,
  skip: readonly string[] = [],
): Promise<string[]> {
  const errors: string[] = [];
  for (const label of bulkTargets(action, state, skip)) {
    try {
      if (action === "lock") await invoke("set_placing", { label, placing: false });
      else if (action === "arrange") await invoke("set_placing", { label, placing: true });
      else await invoke("set_overlay_visible", { label, visible: action === "open" });
    } catch (e) {
      errors.push(`${label}: ${String(e)}`);
    }
  }
  return errors;
}
