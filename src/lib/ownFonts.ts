// The user's own fonts for the overlay windows: what each one is for, and how a font file becomes
// a font of the page. Which ones are chosen is in ownFonts.svelte.ts; the app keeps the files (fonts.rs).
import type { FontRole, OwnFont } from "./coreTypes";

export const FONT_ROLES: readonly FontRole[] = ["names", "text", "digits"];

/** The names overlay.css asks for first. As long as nobody adds them, the fonts of the app itself follow. */
export const FAMILIES: Record<FontRole, string> = { names: "Own names", text: "Own text", digits: "Own digits" };

/** What each role looks like without a font of your own. */
export const DEFAULT_FONTS: Record<FontRole, string> = { names: "Unbounded", text: "Lexend Exa", digits: "Inter" };

const EVERY_WEIGHT = "1 1000";
/** From this weight a font is bold already. */
const BOLD = 600;

/** Where a table of a TrueType or OpenType file starts, and how long it is. */
function table(view: DataView, tag: string): [start: number, length: number] | null {
  for (let i = 0; i < view.getUint16(4); i++) {
    const at = 12 + i * 16;
    if (String.fromCharCode(...[0, 1, 2, 3].map((n) => view.getUint8(at + n))) === tag) return [view.getUint32(at + 8), view.getUint32(at + 12)];
  }
  return null;
}

/**
 * The weights a font is used for. One file is one weight: with "normal" the browser makes the bold
 * text itself, which spoils a font that is bold already or that can be every weight. A compressed
 * file (WOFF) does not say which it is.
 */
export function weightsOf(bytes: Uint8Array<ArrayBuffer>, role: FontRole): string {
  // Names are always bold: they get the font exactly as it is.
  if (role === "names") return EVERY_WEIGHT;
  try {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (view.getUint32(0) === 0x774f4646 || view.getUint32(0) === 0x774f4632) return "normal";
    const axes = table(view, "fvar");
    if (axes) {
      const text = String.fromCharCode(...bytes.subarray(axes[0], axes[0] + Math.min(axes[1], 1000)));
      if (text.includes("wght")) return EVERY_WEIGHT;
    }
    const os2 = table(view, "OS/2");
    return os2 && view.getUint16(os2[0] + 4) >= BOLD ? EVERY_WEIGHT : "normal";
  } catch {
    return "normal";
  }
}

/** Makes a font of the page; fails if the browser cannot use the file. */
export async function loadFont(role: FontRole, font: OwnFont): Promise<FontFace> {
  const bytes = Uint8Array.from(atob(font.data), (c) => c.charCodeAt(0));
  const face = new FontFace(FAMILIES[role], bytes, { weight: weightsOf(bytes, role), ...(role === "digits" && { unicodeRange: "U+30-39" }) });
  return face.load();
}

/** Whether every digit is as wide as the others, so that times below each other line up. */
export function evenDigits(widths: readonly number[]): boolean {
  return Math.max(...widths) - Math.min(...widths) <= 0.01 * Math.max(...widths);
}
