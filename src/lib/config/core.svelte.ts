// What the core says about the windows and setups, and the commands that change it.
// Shared by all parts of the configuration window.

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { runBulk, type BulkAction } from "../bulk";
import { readSetups, tileState, type SetupSummary, type TileState } from "../configView";
import { settings } from "../settings.svelte";
import { DRIVER_LABELS, WINDOW_NAMES, type WindowLabel, type WindowName } from "../windows";

class Core {
  visible = $state<Record<string, boolean>>({});
  placing = $state<string[]>([]);
  onTop = $state<Record<string, boolean>>({});
  setups = $state<SetupSummary[]>([]);
  /** Only once the setups are known may one open by itself (else a fresh start would skip it). */
  setupsLoaded = $state(false);
  /** The last thing that went wrong, shown above the footer. */
  error = $state("");
  busy = $state(false);

  readonly driversVisible = $derived(DRIVER_LABELS.filter((l) => this.visible[l]).length);
  /** My driver counts as one window, however many are open. */
  readonly shownCount = $derived(WINDOW_NAMES.filter((l) => this.visible[l]).length + (this.driversVisible > 0 ? 1 : 0));
  /** A driver window without a driver has nothing to show: "Show all" skips it. */
  readonly emptySlots = $derived(DRIVER_LABELS.filter((_, i) => !settings.value.drivers[i]));

  #refreshing: Promise<void> | null = null;
  #again = false;

  /**
   * Reads the state of the windows. Opening a setup reports every window separately; while a
   * read is under way those reports share one more read, instead of queueing one each.
   */
  refresh(): Promise<void> {
    this.#again = true;
    this.#refreshing ??= this.#read();
    return this.#refreshing;
  }

  async #read() {
    while (this.#again) {
      this.#again = false;
      try {
        const [visible, placing, onTop, setups] = await Promise.all([
          invoke<Record<string, boolean>>("overlay_visibility"),
          invoke<string[]>("placing_state"),
          invoke<Record<string, boolean>>("on_top_state"),
          invoke("setups_state"),
        ]);
        this.visible = visible;
        this.placing = placing;
        this.onTop = onTop;
        this.setups = readSetups(setups);
        this.setupsLoaded = true;
      } catch (e) {
        this.error = String(e);
      }
    }
    this.#refreshing = null;
  }

  /** Runs commands, shows what went wrong, and reads the new state. `block`: buttons wait until it is done. */
  async run(work: () => Promise<unknown>, block = false) {
    this.error = "";
    if (block) this.busy = true;
    try {
      await work();
    } catch (e) {
      this.error = String(e);
    }
    await this.refresh();
    if (block) this.busy = false;
  }

  /**
   * Opening a window starts it in placing mode: visible, with its own controls, until
   * you lock it (Esc or Done). A click on a locked window unlocks it again.
   */
  toggle(label: WindowLabel) {
    return this.run(() => invoke("set_overlay_visible", { label, visible: !this.visible[label] }));
  }

  /** Move or resize an open window again: it gets its yellow frame back until you press Done. */
  place(label: WindowLabel) {
    return this.run(() => invoke("set_placing", { label, placing: true }));
  }

  /** Puts a window on the screen and desktop you are looking at, wherever it was; then as `place`. */
  bringHere(label: WindowLabel) {
    return this.run(() => invoke("bring_window_here", { label }));
  }

  /** "Always on top" of a window, normally the configuration window itself: the same choice as in the menu. */
  setOnTop(on: boolean, label: WindowLabel | "config" = "config") {
    return this.run(() => invoke("set_on_top", { label, on }));
  }

  /** `skip`: windows that "open" leaves closed, next to the driver windows without a driver. */
  all(action: BulkAction, skip: readonly string[] = []) {
    return this.run(async () => {
      await this.refresh();
      const errors = await runBulk(action, this, invoke, [...this.emptySlots, ...skip]);
      if (errors.length > 0) this.error = errors.join("; ");
      // Each opened window takes the keyboard; give it back, so "Lock all" is one click.
      if (action === "open") await getCurrentWindow().setFocus();
    }, true);
  }

  /**
   * The switch of "My driver": hides every driver window that is shown, or shows every
   * one that has a driver. Gives false when there is no driver to show yet.
   */
  async toggleDrivers(): Promise<boolean> {
    const on = this.driversVisible > 0;
    const targets = DRIVER_LABELS.filter((l, i) => (on ? this.visible[l] : settings.value.drivers[i]));
    if (targets.length === 0) return false;
    await this.run(async () => {
      for (const label of targets) await invoke("set_overlay_visible", { label, visible: !on });
    });
    return true;
  }

  stateOf(name: WindowName): TileState {
    if (name !== "driver") return tileState(name, this.visible, this.placing, this.onTop);
    // The driver row sums up its windows: the state that needs the user most wins.
    const states = DRIVER_LABELS.map((l) => tileState(l, this.visible, this.placing, this.onTop));
    return (["moving", "covered", "shown"] as const).find((st) => states.includes(st)) ?? "hidden";
  }
}

export const core = new Core();
