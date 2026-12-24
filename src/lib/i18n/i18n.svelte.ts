// Reactive wrapper around core.ts. Components call i18n.t("key") and update
// automatically when the language changes.
import {
  DEFAULT_LOCALE,
  resolveLocale,
  translate,
  type Locale,
  type MessageKey,
  type Params,
} from "./core";
import { intlLocale } from "./format";

const STORAGE_KEY = "companion.locale";

function readStoredLocale(): Locale {
  // English by default, independent of the system language. A saved choice
  // (set with setLocale) overrides that.
  try {
    return resolveLocale(localStorage.getItem(STORAGE_KEY)) ?? DEFAULT_LOCALE;
  } catch {
    return DEFAULT_LOCALE;
  }
}

const initialLocale = readStoredLocale();
let current = $state<Locale>(initialLocale);

function applyDocumentLanguage(locale: Locale) {
  if (typeof document !== "undefined") document.documentElement.lang = intlLocale(locale);
}
applyDocumentLanguage(initialLocale);

export const i18n = {
  get locale(): Locale {
    return current;
  },
  setLocale(next: string) {
    const resolved = resolveLocale(next);
    if (!resolved) return;
    current = resolved;
    applyDocumentLanguage(resolved);
    try {
      localStorage.setItem(STORAGE_KEY, resolved);
    } catch {
      /* storage unavailable: the choice just lasts until the app closes */
    }
  },
  // An arrow function, so `i18n.t` can be passed on by itself.
  t: (key: MessageKey, params?: Params): string => translate(current, key, params),
};
