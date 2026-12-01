// Pure translation logic (no Svelte, no browser) so it can be unit-tested.
import { en, type MessageKey } from "./locales/en";
import { nl } from "./locales/nl";

export type { MessageKey };
export type Params = Record<string, string | number>;
export type Dictionary = Record<MessageKey, string>;

/** To add a language: create locales/<code>.ts and register it here. */
export const locales = { en, nl } as const satisfies Record<string, Dictionary>;
export type Locale = keyof typeof locales;

/** Each language in its own language, for the language picker. */
export const LOCALE_NAMES: Record<Locale, string> = { en: "English", nl: "Nederlands" };

export const DEFAULT_LOCALE: Locale = "en";
export const SUPPORTED_LOCALES = Object.keys(locales) as Locale[];

/** Turns "nl", "nl-NL" or "NL_nl" into a supported locale, or null. */
export function resolveLocale(candidate: string | null | undefined): Locale | null {
  if (!candidate) return null;
  const base = candidate.trim().toLowerCase().split(/[-_]/)[0];
  return (SUPPORTED_LOCALES as string[]).includes(base) ? (base as Locale) : null;
}

export function hasMessage(key: string): key is MessageKey {
  return Object.prototype.hasOwnProperty.call(en, key);
}

/**
 * Looks up a message. Falls back to English, then to the key itself, so a
 * missing translation never shows an empty label. `{name}` placeholders are
 * replaced; unknown placeholders are left as they are.
 */
export function translate(
  locale: Locale,
  key: MessageKey,
  params?: Params,
  dictionaries: Partial<Record<string, Partial<Dictionary>>> = locales,
): string {
  const template = dictionaries[locale]?.[key] ?? en[key] ?? key;
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match,
  );
}
