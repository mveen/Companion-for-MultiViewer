// Has the core look for a newer version, and Tauri's updater install it when the user
// presses Install. Only the configuration window uses this (and only it may:
// src-tauri/capabilities/config.json). The steps and their wording: updates.ts.
import { invoke } from "@tauri-apps/api/core";
import { Update } from "@tauri-apps/plugin-updater";
import { settings } from "./settings.svelte";
import { errorText, stillWanted, type UpdatePhase } from "./updates";

/** The answer of the core (src-tauri/src/updates.rs). */
type Answer = { update: (ConstructorParameters<typeof Update>[0] & { test: boolean }) | null; testFailed: boolean };

class UpdaterStore {
  phase = $state<UpdatePhase>({ kind: "idle" });
  private found: Update | null = null;
  /** Counts the questions: an answer to an older one no longer counts. */
  private asked = 0;

  /**
   * Asks whether there is a newer version. At startup (`manual` false) only a found
   * update is shown: being offline or up to date then says nothing.
   */
  async look(manual: boolean) {
    const busy = this.phase.kind === "checking" || this.phase.kind === "downloading" || this.phase.kind === "restarting";
    if (busy) return;
    // An update that was already found stays on offer; asking again changes nothing.
    if (this.phase.kind === "available") return;
    this.phase = { kind: "checking", manual };
    const question = ++this.asked;
    try {
      const { update, testFailed } = await invoke<Answer>("look_for_update", { testVersions: settings.value.testVersions });
      if (question !== this.asked) return;
      if (update) {
        this.found = new Update(update);
        this.phase = { kind: "available", version: update.version, notes: (update.body ?? "").trim(), test: update.test };
        // Switched off while the answer was on its way.
        if (!stillWanted(update, settings.value.testVersions)) this.dismiss();
      } else {
        this.phase = manual ? { kind: "upToDate", testFailed } : { kind: "idle" };
      }
    } catch (e) {
      if (question !== this.asked) return;
      console.warn("[companion] update check failed:", e);
      this.phase = manual ? { kind: "failed", step: "check", message: errorText(e) } : { kind: "idle" };
    }
  }

  /** The switch for test versions. On: looks at once. Off: a test version is no longer on offer. */
  setTestVersions(on: boolean) {
    settings.update({ testVersions: on });
    if (on) {
      // Ask again: a normal version that is already on offer may not be the newest any more.
      this.dismiss();
      void this.look(true);
    } else if (this.phase.kind === "available" && !stillWanted(this.phase, on)) this.dismiss();
  }

  /** Downloads, checks the signature, installs and restarts. */
  async install() {
    const update = this.found;
    if (!update || this.phase.kind !== "available") return;
    const version = update.version;
    this.phase = { kind: "downloading", version, received: 0, total: null };
    try {
      let received = 0;
      let total: number | null = null;
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") total = event.data.contentLength ?? null;
        else if (event.event === "Progress") received += event.data.chunkLength;
        this.phase = { kind: "downloading", version, received, total };
      });
      this.phase = { kind: "restarting", version };
      await invoke("restart_app");
    } catch (e) {
      console.warn("[companion] update install failed:", e);
      this.phase = { kind: "failed", step: "install", message: errorText(e) };
    }
  }

  /** Not now: hides the bar until the next start (or the next check by hand). */
  dismiss() {
    if (this.phase.kind === "downloading" || this.phase.kind === "restarting") return;
    void this.found?.close().catch(() => {});
    this.found = null;
    this.phase = { kind: "idle" };
  }
}

export const updater = new UpdaterStore();
