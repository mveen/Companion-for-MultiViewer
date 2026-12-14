// Looks for a newer version with Tauri's updater and installs it when the user
// presses Install. Only the configuration window uses this (and only it may:
// src-tauri/capabilities/config.json). The steps and their wording: updates.ts.
import { invoke } from "@tauri-apps/api/core";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { errorText, type UpdatePhase } from "./updates";

/** Give up asking after this long, so a slow network never leaves "Checking…" on screen. */
const CHECK_TIMEOUT_MS = 20_000;

class UpdaterStore {
  phase = $state<UpdatePhase>({ kind: "idle" });
  private found: Update | null = null;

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
    try {
      const update = await check({ timeout: CHECK_TIMEOUT_MS });
      if (update) {
        this.found = update;
        this.phase = { kind: "available", version: update.version, notes: (update.body ?? "").trim() };
      } else {
        this.phase = manual ? { kind: "upToDate" } : { kind: "idle" };
      }
    } catch (e) {
      console.warn("[companion] update check failed:", e);
      this.phase = manual ? { kind: "failed", step: "check", message: errorText(e) } : { kind: "idle" };
    }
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
