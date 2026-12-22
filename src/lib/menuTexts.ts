// The texts of the macOS menu bar in the chosen language. The menu itself is built in
// src-tauri/src/app_menu.rs, which fills in {app}.
import type { MessageKey } from "./i18n/core";
import { en } from "./i18n/locales/en";

const PREFIX = "menu.bar.";

export function menuTexts(t: (key: MessageKey) => string): Record<string, string> {
  const keys = (Object.keys(en) as MessageKey[]).filter((key) => key.startsWith(PREFIX));
  return Object.fromEntries(keys.map((key) => [key.slice(PREFIX.length), t(key)]));
}
