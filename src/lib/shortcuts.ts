// Global keyboard shortcuts: what they do, their default keys, and turning a key
// press into the text the app keeps ("Control+Alt+KeyR") and shows ("⌃⌥R").
// The keys are registered by the app itself (src-tauri/src/shortcuts.rs), so they
// also work while MultiViewer or another app is in front. Pure functions, unit-tested.

/** Must match `Action::key` in src-tauri/src/shortcuts.rs (checked by shortcuts.test.ts). */
export const SHORTCUT_ACTIONS = [
  "pauseAll",
  "skipRedFlag",
  "sessionStart",
  "back",
  "forward",
  "return",
  "toggleOverlays",
  "away",
] as const;
export type ShortcutAction = (typeof SHORTCUT_ACTIONS)[number];
export type ShortcutKeys = Record<ShortcutAction, string>;

/** Control + Option (⌃⌥) with a key: hardly used by macOS or other apps. */
export const DEFAULT_SHORTCUTS: ShortcutKeys = {
  pauseAll: "Control+Alt+Space",
  skipRedFlag: "Control+Alt+KeyR",
  sessionStart: "Control+Alt+KeyG",
  back: "Control+Alt+ArrowLeft",
  forward: "Control+Alt+ArrowRight",
  return: "Control+Alt+KeyB",
  toggleOverlays: "Control+Alt+KeyO",
  away: "Control+Alt+KeyA",
};

/** Seconds before the end of a red flag (or the session start) where a skip lands. */
export const LEAD_IN_MIN = 0;
export const LEAD_IN_MAX = 120;
export const LEAD_IN_DEFAULT = 30;

/** How the app answered for each shortcut (`Registration` in shortcuts.rs). */
export type Registration = "ok" | "off" | "invalid" | "duplicate" | "taken";

const MODIFIERS = ["Control", "Alt", "Shift", "Super"] as const;
const MODIFIER_SIGNS: Record<(typeof MODIFIERS)[number], string> = { Control: "⌃", Alt: "⌥", Shift: "⇧", Super: "⌘" };

/** Keys the app can register (a subset of the codes the Rust side understands). */
const NAMED_KEYS: Record<string, string> = {
  Space: "Space",
  ArrowLeft: "←",
  ArrowRight: "→",
  ArrowUp: "↑",
  ArrowDown: "↓",
  Enter: "↩",
  Tab: "⇥",
  Backspace: "⌫",
  Delete: "⌦",
  Home: "↖",
  End: "↘",
  PageUp: "⇞",
  PageDown: "⇟",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  BracketLeft: "[",
  BracketRight: "]",
  Minus: "-",
  Equal: "=",
  Backquote: "`",
};

function keyLabel(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-9]|20)$/.test(code)) return code;
  return NAMED_KEYS[code] ?? null;
}

function isFunctionKey(code: string): boolean {
  return /^F([1-9]|1[0-9]|20)$/.test(code);
}

/** Splits "Control+Alt+KeyR" into its modifiers and key; null if it is not one we make. */
function split(text: string): { mods: Set<string>; key: string } | null {
  const parts = text.split("+");
  const key = parts.pop() ?? "";
  if (keyLabel(key) === null) return null;
  const mods = new Set<string>();
  for (const p of parts) {
    if (!(MODIFIERS as readonly string[]).includes(p) || mods.has(p)) return null;
    mods.add(p);
  }
  return { mods, key };
}

/** Can this be a global shortcut? Needs ⌃, ⌥ or ⌘ (otherwise normal typing breaks), except F-keys. */
export function isUsable(text: string): boolean {
  const s = split(text);
  if (!s) return false;
  return s.mods.has("Control") || s.mods.has("Alt") || s.mods.has("Super") || isFunctionKey(s.key);
}

/** How a shortcut is shown, the macOS way: ⌃⌥⇧⌘ then the key. "" when off or unknown. */
export function shortcutLabel(text: string): string {
  const s = split(text);
  if (!s) return "";
  const signs = MODIFIERS.filter((m) => s.mods.has(m)).map((m) => MODIFIER_SIGNS[m]).join("");
  const key = keyLabel(s.key) ?? "";
  return key.length > 1 && signs ? `${signs} ${key}` : `${signs}${key}`;
}

export type KeyPress = Pick<KeyboardEvent, "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

/**
 * Turns a key press into a shortcut. `null` while only modifiers are held, or for a
 * key that cannot be used; check `isUsable` for the modifier rule.
 */
export function fromKeyPress(e: KeyPress): string | null {
  if (keyLabel(e.code) === null) return null;
  const mods = [e.ctrlKey && "Control", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean);
  return [...mods, e.code].join("+");
}

/** Any input to a valid set of keys: unknown or broken entries fall back to the default, "" stays off. */
export function normalizeShortcuts(raw: unknown): ShortcutKeys {
  const input = typeof raw === "object" && raw !== null ? (raw as Record<string, unknown>) : {};
  const out = { ...DEFAULT_SHORTCUTS };
  for (const action of SHORTCUT_ACTIONS) {
    const value = input[action];
    if (value === "") out[action] = "";
    else if (typeof value === "string" && split(value) && isUsable(value)) out[action] = value;
  }
  return out;
}

/** The action that already uses these keys, other than `except`. */
export function usedBy(keys: ShortcutKeys, text: string, except: ShortcutAction): ShortcutAction | null {
  const want = split(text);
  if (!want) return null;
  for (const action of SHORTCUT_ACTIONS) {
    if (action === except) continue;
    const other = split(keys[action]);
    if (other && other.key === want.key && [...other.mods].sort().join() === [...want.mods].sort().join()) return action;
  }
  return null;
}
