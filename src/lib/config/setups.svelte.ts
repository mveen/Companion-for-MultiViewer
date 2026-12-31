// Setups in the configuration window: which one is chosen, saving and deleting, and
// opening the right one by itself for a new session, with MultiViewer's video windows after it.

import { invoke } from "@tauri-apps/api/core";
import { autoStatus, findSetup, readHandled, readSessionType, type Handled, type ProfileKind } from "../configView";
import { i18n } from "../i18n/i18n.svelte";
import { live } from "../live.svelte";
import { settings } from "../settings.svelte";
import { core } from "./core.svelte";

/** The setup opened last, by hand or by itself. Kept for the next start. */
const LAST_SETUP_KEY = "companion.lastSetup";
/** The session a setup already opened for. Survives a reload of this window, not a restart. */
const HANDLED_KEY = "companion.setupSession";

type Arranging = { state: "idle" | "failed" } | { state: "busy" | "waiting"; name: string } | { state: "missing"; names: string[] };

class Setups {
  chosen = $state(localStorage.getItem(LAST_SETUP_KEY) ?? "");
  /** The line below the list: saving under a name, or making sure about deleting. */
  mode = $state<"none" | "save" | "delete">("none");
  saveName = $state("");
  saveSession = $state<ProfileKind | "">("");
  savePlayers = $state(true);
  /** MultiViewer's video windows of the setup that was opened last: loading them takes a while. */
  arranging = $state.raw<Arranging>({ state: "idle" });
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

  /** MultiViewer's video windows that are open now. */
  readonly playersOpen = $derived(live.sync?.titles ?? []);

  /** It should open a setup by itself, but cannot: the setup page says why. */
  readonly needsAttention = $derived(["failed", "unmarked", "otherScreens"].includes(this.auto.state));
  /** The video windows are not (all) there: the setup page says why. */
  readonly playersNeedAttention = $derived(["waiting", "missing", "failed"].includes(this.arranging.state));

  /**
   * A new session in MultiViewer opens its setup by itself, once per session. Only a
   * setup that was found counts: marking or saving one later still opens it.
   * Call from an effect.
   */
  openAutomatically() {
    if (this.auto.state !== "open" || core.busy) return;
    const session = readSessionType(live.sessionType);
    if (!session) return;
    const { name } = this.auto;
    // Noted before it opens, so a setup that fails is not tried again and again.
    this.#setHandled({ id: session.id, name });
    void this.open(name).then((opened) => {
      if (!opened && this.#handled?.id === session.id) this.#setHandled({ id: session.id, name, failed: true });
    });
  }

  /** Opens or moves the video windows of this setup, if it has them. */
  async #arrange(name: string) {
    if (!findSetup(core.setups, name)?.players.length) {
      this.arranging = { state: "idle" };
      return;
    }
    const mine: Arranging = { state: "busy", name };
    this.arranging = mine;
    let next: Arranging;
    try {
      const missing = await invoke<string[]>("arrange_players", { name });
      next = missing.length > 0 ? { state: "missing", names: missing } : { state: "idle" };
    } catch (e) {
      next = String(e) === "noPlayers" ? { state: "waiting", name } : { state: "failed" };
    }
    // Another setup was opened meanwhile: that one counts.
    if (this.arranging === mine) this.arranging = next;
  }

  /** No video was open yet, so nobody knew which broadcast: go on when there is one. Call from an effect. */
  arrangeWhenOpen(): (() => void) | undefined {
    if (this.arranging.state !== "waiting" || this.playersOpen.length === 0) return;
    const { name } = this.arranging;
    // A pause, so that a list that is just out of date does not keep asking.
    const timer = setTimeout(() => void this.#arrange(name), 1000);
    return () => clearTimeout(timer);
  }

  #setHandled(handled: Handled) {
    this.#handled = handled;
    sessionStorage.setItem(HANDLED_KEY, JSON.stringify(handled));
  }

  #remember(name: string) {
    this.chosen = name;
    localStorage.setItem(LAST_SETUP_KEY, name);
  }

  /** Gives false when it could not be opened. */
  async open(name: string): Promise<boolean> {
    if (!name) return false;
    let opened = false;
    await core.run(async () => {
      await invoke("open_setup", { name });
      this.#remember(name);
      opened = true;
    }, true);
    if (opened) void this.#arrange(name);
    // Opened by hand after all: then the line about it is right again.
    if (opened && this.#handled?.failed && this.#handled.name === name) this.#setHandled({ id: this.#handled.id, name });
    return opened;
  }

  /** "Save…": fill in the chosen setup, so updating it is one click. */
  startSaving() {
    core.error = "";
    this.saveName = this.current?.name ?? "";
    this.saveSession = this.current?.session ?? "";
    this.savePlayers = this.current ? this.current.players.length > 0 : true;
    this.mode = "save";
  }

  async save() {
    core.error = "";
    const name = this.saveName.trim();
    if (!name) return;
    try {
      await invoke("save_setup", { name, session: this.saveSession || null, players: this.savePlayers });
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
