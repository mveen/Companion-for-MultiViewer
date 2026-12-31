// Starting MultiViewer from the settings window: with the button, or by itself once when
// Companion starts. Closing MultiViewer later is your choice: then it stays closed.

import { invoke } from "@tauri-apps/api/core";
import { live } from "../live.svelte";
import { settings } from "../settings.svelte";

/** Companion already looked whether MultiViewer had to start. Survives a reload of this window, not a restart. */
const LOOKED_KEY = "companion.lookedForMultiViewer";
/** It normally answers within seconds. At its start it first installs an update, and that takes longer. */
const STARTING_MS = 30_000;

class MultiViewer {
  state = $state<"idle" | "starting" | "slow" | "notFound">("idle");
  #timer: ReturnType<typeof setTimeout> | undefined;

  async start() {
    clearTimeout(this.#timer);
    this.state = "starting";
    try {
      await invoke("start_multiviewer", { live: settings.value.openLiveSession });
      this.#timer = setTimeout(() => (this.state = "slow"), STARTING_MS);
    } catch {
      this.state = "notFound";
    }
  }

  /** Call from an effect. The first thing the core says about the connection decides. */
  startAutomatically() {
    const kind = live.connection?.kind;
    if (!kind) return;
    if (kind !== "disconnected") {
      clearTimeout(this.#timer);
      this.state = "idle";
    }
    if (sessionStorage.getItem(LOOKED_KEY)) return;
    sessionStorage.setItem(LOOKED_KEY, "1");
    if (kind === "disconnected" && settings.value.startMultiViewer) void this.start();
  }
}

export const multiviewer = new MultiViewer();
