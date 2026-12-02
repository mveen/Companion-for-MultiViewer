// Reactive wrapper around core.ts. Components call i18n.t("key") and update
// automatically when the language changes.
import {
  DEFAULT_LOCALE,
  hasMessage,
  resolveLocale,
  translate,
  type Locale,
  type MessageKey,
  type Params,
} from "./core";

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
  if (typeof document !== "undefined") document.documentElement.lang = locale;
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
  t(key: MessageKey, params?: Params): string {
    return translate(current, key, params);
  },
  /** Translates `prefix.value` if it exists, otherwise returns `value` as-is. */
  tOr(prefix: string, value: string): string {
    const key = `${prefix}.${value}`;
    return hasMessage(key) ? translate(current, key) : value;
  },
};
