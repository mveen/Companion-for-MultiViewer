// Choosing your own fonts in the settings window. Showing them is up to ownFonts.svelte.ts, as in every window.
import { invoke } from "@tauri-apps/api/core";
import type { FontRole, OwnFont } from "../coreTypes";
import { i18n } from "../i18n/i18n.svelte";
import { FONT_ROLES, loadFont } from "../ownFonts";
import { ownFonts } from "../ownFonts.svelte";

class FontChoice {
  error = $state("");
  busy = $state(false);

  choose(role: FontRole) {
    return this.#work(async () => {
      const font = await invoke<OwnFont | null>("open_font", { filter: i18n.t("fonts.fileKind") });
      if (!font) return;
      // First see whether it works: a file that cannot be used never replaces one that can.
      await loadFont(role, font).catch(() => Promise.reject(new Error("notFont")));
      await invoke("save_font", { role, font });
    });
  }

  /** Back to the fonts of the app itself. */
  reset(roles: readonly FontRole[] = FONT_ROLES) {
    return this.#work(async () => {
      for (const role of roles) if (ownFonts.names[role] !== undefined) await invoke("save_font", { role, font: null });
    });
  }

  async #work(work: () => Promise<void>) {
    this.error = "";
    this.busy = true;
    try {
      await work();
    } catch (e) {
      const reason = e instanceof Error ? e.message : String(e);
      this.error = reason === "notFont" || reason === "tooLarge" ? i18n.t(`fonts.refused.${reason}`) : i18n.t("fonts.failed", { reason });
    } finally {
      this.busy = false;
    }
  }
}

export const fonts = new FontChoice();
