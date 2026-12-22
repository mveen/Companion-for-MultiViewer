// Dates and times in international notation for every window: always a
// 24-hour clock (never AM/PM), and English means British English ("11 Dec 2026",
// not "Dec 11, 2026"). Pure functions, so they can be unit-tested.
import type { Locale } from "./core";

/** The region each app language is written for; "en" alone would mean US English. */
const INTL_LOCALES: Record<Locale, string> = { en: "en-GB", nl: "nl-NL", de: "de-DE", fr: "fr-FR", es: "es-ES" };

/** The full locale tag for Intl and for <html lang>; unknown input falls back to British English. */
export function intlLocale(locale: string): string {
  return INTL_LOCALES[locale as Locale] ?? INTL_LOCALES.en;
}

/** "14:05", or "14:05:09" with seconds, in the reader's time zone. */
export function formatClock(
  time: Date | number,
  locale: string,
  options: { seconds?: boolean; timeZone?: string } = {},
): string {
  return new Intl.DateTimeFormat(intlLocale(locale), {
    hour: "2-digit",
    minute: "2-digit",
    second: options.seconds ? "2-digit" : undefined,
    hourCycle: "h23",
    timeZone: options.timeZone,
  }).format(time);
}

/** "11 Dec 2026, 14:05" (en) or "11 dec 2026 14:05" (nl), in the reader's time zone. */
export function formatDateTime(time: Date | number, locale: string, timeZone?: string): string {
  return new Intl.DateTimeFormat(intlLocale(locale), {
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
    timeZone,
  }).format(time);
}
