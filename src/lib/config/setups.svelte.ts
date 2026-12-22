// Setups in the configuration window: which one is chosen, saving and deleting, and
// opening the right one by itself for a new session.

import { invoke } from "@tauri-apps/api/core";
import { autoStatus, findSetup, readHandled, readSessionType, type ProfileKind } from "../configView";
import { i18n } from "../i18n/i18n.svelte";
import { live } from "../live.svelte";
import { settings } from "../settings.svelte";
import { core } from "./core.svelte";

/** The setup opened last, by hand or by itself. Kept for the next start. */
const LAST_SETUP_KEY = "companion.lastSetup";
/** The session a setup already opened for. Survives a reload of this window, not a restart. */
const HANDLED_KEY = "companion.setupSession";

class Setups {
  chosen = $state(localStorage.getItem(LAST_SETUP_KEY) ?? "");
  /** The line below the list: saving under a name, or making sure about deleting. */
  mode = $state<"none" | "save" | "delete">("none");
  saveName = $state("");
  saveSession = $state<ProfileKind | "">("");
  /** Shown for a moment after saving. */
  justSaved = $state("");
  #savedTimer: ReturnType<typeof setTimeout> | undefined;
  #handled = $state(readHandled(sessionStorage.getItem(HANDLED_KEY)));

  readonly current = $derived(findSetup(core.setups, this.chosen));
  readonly saveReplaces = $derived(findSetup(core.setups, this.saveName) !== undefined);
  readonly auto = $derived(
    core.setupsLoaded
      ? autoStatus(readSessionType(live.sessionType), this.#handled, settings.value.autoProfile, core.setups)
      : ({ state: "waiting" } as const),
  );

  /**
   * A new session in MultiViewer opens its setup by itself, once per session. Only a
   * setup that really opened counts: marking or saving one later still opens it.
   * Call from an effect.
   */
  openAutomatically() {
    if (this.auto.state !== "open" || core.busy) return;
    const session = readSessionType(live.sessionType);
    if (!session) return;
    this.#handled = { id: session.id, name: this.auto.name };
    sessionStorage.setItem(HANDLED_KEY, JSON.stringify(this.#handled));
    void this.open(this.auto.name);
  }

  #remember(name: string) {
    this.chosen = name;
    localStorage.setItem(LAST_SETUP_KEY, name);
  }

  async open(name: string) {
    if (!name) return;
    await core.run(async () => {
      await invoke("open_setup", { name });
      this.#remember(name);
    }, true);
  }

  /** "Save…": fill in the chosen setup, so updating it is one click. */
  startSaving() {
    core.error = "";
    this.saveName = this.current?.name ?? "";
    this.saveSession = this.current?.session ?? "";
    this.mode = "save";
  }

  async save() {
    core.error = "";
    const name = this.saveName.trim();
    if (!name) return;
    try {
      await invoke("save_setup", { name, session: this.saveSession || null });
      await core.refresh();
      this.#remember(findSetup(core.setups, name)?.name ?? name);
      this.mode = "none";
      this.justSaved = name;
      clearTimeout(this.#savedTimer);
      this.#savedTimer = setTimeout(() => (this.justSaved = ""), 2500);
    } catch (e) {
      const reason = String(e);
      core.error = reason === "noWindows" ? i18n.t("config.setup.saveFirst") : reason === "noName" ? i18n.t("config.setup.nameFirst") : reason;
    }
  }

  async delete() {
    await core.run(async () => {
      try {
        await invoke("delete_setup", { name: this.chosen });
        this.#remember("");
      } finally {
        this.mode = "none";
      }
    });
  }
}

export const setups = new Setups();
