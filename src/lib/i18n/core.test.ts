import { describe, expect, it } from "vitest";
import {
  DEFAULT_LOCALE,
  SUPPORTED_LOCALES,
  locales,
  resolveLocale,
  translate,
} from "./core";
import { en } from "./locales/en";

const placeholders = (text: string) =>
  [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

describe("locales", () => {
  it("defaults to English", () => {
    expect(DEFAULT_LOCALE).toBe("en");
  });

  it.each(SUPPORTED_LOCALES)("%s has exactly the same keys as English", (locale) => {
    expect(Object.keys(locales[locale]).sort()).toEqual(Object.keys(en).sort());
  });

  it.each(SUPPORTED_LOCALES)("%s has no empty texts", (locale) => {
    for (const [key, text] of Object.entries(locales[locale])) {
      expect(text.trim(), `${locale}:${key}`).not.toBe("");
    }
  });

  it.each(SUPPORTED_LOCALES)("%s uses the same placeholders as English", (locale) => {
    for (const key of Object.keys(en) as (keyof typeof en)[]) {
      expect(placeholders(locales[locale][key]), `${locale}:${key}`).toEqual(
        placeholders(en[key]),
      );
    }
  });

  // Timing in Formula 1 has a decimal point everywhere, so the explanations do too.
  it.each(SUPPORTED_LOCALES)("%s writes decimals with a point", (locale) => {
    for (const [key, text] of Object.entries(locales[locale])) expect(text, `${locale}:${key}`).not.toMatch(/\d,\d/);
  });
});

describe("resolveLocale", () => {
  it("accepts supported languages and regional variants", () => {
    expect(resolveLocale("en")).toBe("en");
    expect(resolveLocale("nl")).toBe("nl");
    expect(resolveLocale("nl-NL")).toBe("nl");
    expect(resolveLocale("NL_be")).toBe("nl");
    expect(resolveLocale(" en-GB ")).toBe("en");
  });

  it("rejects everything else", () => {
    expect(resolveLocale("xx")).toBeNull();
    expect(resolveLocale("")).toBeNull();
    expect(resolveLocale(null)).toBeNull();
    expect(resolveLocale(undefined)).toBeNull();
  });
});

describe("translate", () => {
  it("returns the text for the chosen language", () => {
    expect(translate("en", "track.yellow")).toBe("Yellow flag");
    expect(translate("nl", "track.yellow")).toBe("Gele vlag");
  });

  it("fills in placeholders and leaves unknown ones untouched", () => {
    expect(translate("en", "raceControl.lap", { lap: 6 })).toBe(
      "Lap 6",
    );
    expect(translate("en", "raceControl.lap")).toBe(
      "Lap {lap}",
    );
    expect(translate("en", "raceControl.lap", { other: 1 })).toBe(
      "Lap {lap}",
    );
  });

  it("falls back to English when a language lacks a key", () => {
    const partial = { nl: { "track.red": "Rood" } };
    expect(translate("nl", "track.red", undefined, partial)).toBe("Rood");
    expect(translate("nl", "track.yellow", undefined, partial)).toBe("Yellow flag");
  });

  it("falls back to the key when nothing is known", () => {
    expect(translate("en", "nope" as never)).toBe("nope");
  });
});
