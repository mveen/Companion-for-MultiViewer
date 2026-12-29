import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { DEFAULT_FONTS, evenDigits, FAMILIES, FONT_ROLES, weightsOf } from "./ownFonts";

/** A font file with only what `weightsOf` looks at. */
function file(weight: number, axis = ""): Uint8Array<ArrayBuffer> {
  const bytes = new Uint8Array(100);
  const view = new DataView(bytes.buffer);
  const write = (at: number, text: string) => bytes.set([...text].map((c) => c.charCodeAt(0)), at);
  view.setUint32(0, 0x00010000);
  view.setUint16(4, axis ? 2 : 1);
  write(12, "OS/2");
  view.setUint32(20, 60);
  view.setUint32(24, 10);
  view.setUint16(64, weight);
  if (axis) {
    write(28, "fvar");
    view.setUint32(36, 80);
    view.setUint32(40, 20);
    write(90, axis);
  }
  return bytes;
}

describe("your own fonts", () => {
  it("get bold text made by the browser, unless the font is bold or can be itself", () => {
    expect(weightsOf(file(400), "text")).toBe("normal");
    expect(weightsOf(file(700), "text")).toBe("1 1000");
    expect(weightsOf(file(400, "wght"), "digits")).toBe("1 1000");
    expect(weightsOf(file(400, "wdth"), "digits")).toBe("normal");
  });

  it("show names exactly as in the file", () => {
    expect(weightsOf(file(400), "names")).toBe("1 1000");
  });

  it("survive a damaged or compressed file", () => {
    expect(weightsOf(new Uint8Array(3), "text")).toBe("normal");
    expect(weightsOf(file(400).slice(0, 20), "text")).toBe("normal");
    expect(weightsOf(new Uint8Array([0x77, 0x4f, 0x46, 0x32, 255, 255, 1]), "text")).toBe("normal");
  });

  it("have digits of one width, or not", () => {
    expect(evenDigits([100, 100.4, 100])).toBe(true);
    expect(evenDigits([100, 80, 100])).toBe(false);
  });

  it("come first in the overlay windows, before the fonts named in the settings", () => {
    const css = (name: string) => readFileSync(new URL(name, import.meta.url), "utf8");
    for (const role of FONT_ROLES) expect(css("overlay.css")).toContain(`"${FAMILIES[role]}"`);
    expect(css("theme.css")).toContain(`--default-names: "${DEFAULT_FONTS.names}"`);
    expect(css("theme.css")).toContain(`--default-text: "${DEFAULT_FONTS.text}"`);
    expect(css("digits.css")).toContain("@fontsource/inter/");
  });
});
