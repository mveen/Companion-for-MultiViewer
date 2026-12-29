// Gives every window of the app the fonts the user chose, and follows a change while it is open.
import { invoke } from "@tauri-apps/api/core";
import type { FontRole, OwnFont } from "./coreTypes";
import { listenAll } from "./events";
import { FONT_ROLES, loadFont } from "./ownFonts";

class OwnFonts {
  /** The name of the font in use per role; missing = the font of the app itself. */
  names = $state.raw<Partial<Record<FontRole, string>>>({});
  #faces: FontFace[] = [];
  #round = 0;

  start(): () => void {
    void this.#read();
    return listenAll({ "fonts-changed": () => void this.#read() });
  }

  async #read() {
    const round = ++this.#round;
    const names: Partial<Record<FontRole, string>> = {};
    const faces: FontFace[] = [];
    try {
      const fonts = await invoke<Partial<Record<FontRole, OwnFont>>>("own_fonts");
      for (const role of FONT_ROLES) {
        const font = fonts[role];
        if (!font) continue;
        try {
          faces.push(await loadFont(role, font));
          names[role] = font.name;
        } catch (e) {
          console.warn(`could not use the font for ${role}`, e);
        }
      }
    } catch (e) {
      console.warn("could not read the fonts", e);
      return;
    }
    // A newer change is already on its way.
    if (round !== this.#round) return;
    const before = this.#faces;
    for (const face of faces) document.fonts.add(face);
    for (const face of before) document.fonts.delete(face);
    this.#faces = faces;
    this.names = names;
    // Windows that measure their text do that again.
    if (before.length || faces.length) document.fonts.dispatchEvent(new Event("loadingdone"));
  }
}

export const ownFonts = new OwnFonts();
