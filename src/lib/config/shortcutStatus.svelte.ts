// The global keyboard shortcuts as the configuration window sees them: passing the keys
// to the core, and what a shortcut just did (shortcuts.ts, shortcuts.rs).

import { invoke } from "@tauri-apps/api/core";
import type { MessageKey } from "../i18n/core";
import { i18n } from "../i18n/i18n.svelte";
import { settings } from "../settings.svelte";
import type { Registration, ShortcutAction } from "../shortcuts";

type Outcome = { text: string; tone: "ok" | "warn" | "busy" };
type ShortcutEvent = { action: ShortcutAction; state: "running" | "done" | "failed"; detail?: string | null; error?: string };
const SHORTCUT_ERRORS = ["noRedFlag", "live", "noPlayers", "noReturn", "noOverlays", "notFound", "cancelled", "busy", "timingDidNotFollow", "noClock", "notStartedYet"];
function describe(e: ShortcutEvent): Outcome {
  const name = i18n.t(`shortcuts.action.${e.action}` as MessageKey);
  if (e.state === "running") return { text: i18n.t("shortcuts.last.running", { name }), tone: "busy" };
  if (e.state === "failed") {
    const code = e.error ?? "";
    const reason = SHORTCUT_ERRORS.includes(code)
      ? i18n.t(`shortcuts.error.${code}` as MessageKey)
      : i18n.t("shortcuts.error.other", { detail: code });
    return { text: i18n.t("shortcuts.last.failed", { name, reason }), tone: "warn" };
  }
  if (e.detail && ["paused", "resumed", "hidden", "shown", "cancelling", "away", "back"].includes(e.detail)) {
    return { text: i18n.t(`shortcuts.last.${e.detail}` as MessageKey), tone: "ok" };
  }
  return { text: i18n.t("shortcuts.last.done", { name }), tone: "ok" };
}

class ShortcutStatus {
  /** Per action: did the app manage to register it? */
  registration = $state<Partial<Record<ShortcutAction, Registration>>>({});
  /** While keys are being recorded the app lets go of all shortcuts, so the keys reach the page. */
  recording = $state(false);
  /** The last action from a shortcut or the Playback menu. */
  last = $state<Outcome | null>(null);
  /** Only a change in the keys or the lead-in registers again (not every other setting). */
  readonly #config = $derived(JSON.stringify([this.recording ? {} : settings.value.shortcuts, settings.value.skipLeadIn]));

  /** Passes the keys to the core. Call from an effect. */
  register() {
    const [shortcuts, leadIn] = JSON.parse(this.#config) as [Record<string, string>, number];
    const recording = this.recording;
    void invoke<Partial<Record<ShortcutAction, Registration>>>("set_shortcuts", { shortcuts, leadIn })
      .then((r) => {
        if (!recording) this.registration = r;
      })
      .catch(() => {});
  }

  /** What a shortcut (or the Playback menu) just did. */
  show(event: unknown) {
    this.last = describe(event as ShortcutEvent);
  }
}

export const shortcutStatus = new ShortcutStatus();
