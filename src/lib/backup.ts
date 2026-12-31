// Export and import of everything you set up in Companion, as one file: the
// settings and choices kept in the web storage of the windows, and the settings
// files the app keeps in Application Support (window positions, setups, always on
// top, zoom, size of the settings window). Logs are not settings and stay out.
// The Rust side (src-tauri/src/backup.rs) only reads and writes the files in
// BACKUP_FILES; everything else is checked here. Pure functions, unit-tested.

export const BACKUP_APP = "companion-for-multiviewer";
/** Raise when the layout of the file changes; an older app then refuses a newer file. */
export const BACKUP_FORMAT = 1;

/** Web storage keys that go into a backup. */
export const BACKUP_KEYS = [
  "companion.settings",
  "companion.locale",
  "companion.lastSetup",
  "companion.momentsFilter",
  "companion.pitsTab",
] as const;

/** Web storage keys kept out on purpose: they only matter for the session that is running now. */
export const NOT_BACKED_UP = ["companion.setupSession", "companion.lookedForMultiViewer"] as const;

/** Must be the same list as `FILES` in src-tauri/src/backup.rs (checked by backup.test.ts). */
export const BACKUP_FILES = [
  "window-positions.json",
  "window-setups.json",
  "always-on-top.json",
  "zoom.json",
  "config-window.json",
] as const;

export interface Backup {
  app: typeof BACKUP_APP;
  format: number;
  /** When it was made, ISO 8601. */
  exported: string;
  /** The version of Companion that made it, for the reader. */
  version: string;
  storage: Record<string, string>;
  files: Record<string, string>;
}

export interface KeyValueStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export function makeBackup(store: Pick<KeyValueStore, "getItem">, files: Record<string, string>, now: Date, version: string): Backup {
  const storage: Record<string, string> = {};
  for (const key of BACKUP_KEYS) {
    const value = store.getItem(key);
    if (value !== null) storage[key] = value;
  }
  const kept: Record<string, string> = {};
  for (const name of BACKUP_FILES) if (typeof files[name] === "string") kept[name] = files[name];
  return { app: BACKUP_APP, format: BACKUP_FORMAT, exported: now.toISOString(), version, storage, files: kept };
}

export function backupText(backup: Backup): string {
  return JSON.stringify(backup, null, 2) + "\n";
}

/** "Companion settings 2026-12-14.json", in the reader's own date. */
export function backupFileName(now: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `Companion settings ${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}.json`;
}

export interface BackupSummary {
  exported: Date | null;
  version: string;
  /** Number of named window setups in it. */
  setups: number;
  /** Number of windows with a saved position. */
  windows: number;
}

export type ParsedBackup =
  | { ok: true; backup: Backup; summary: BackupSummary }
  | { ok: false; reason: "notBackup" | "newer" | "damaged" };

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function parsesAsJson(text: string): boolean {
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

function count(text: string | undefined, kind: "list" | "object"): number {
  if (text === undefined) return 0;
  try {
    const value: unknown = JSON.parse(text);
    if (kind === "list") return Array.isArray(value) ? value.length : 0;
    return isRecord(value) ? Object.keys(value).length : 0;
  } catch {
    return 0;
  }
}

/**
 * Reads a backup file and checks it before anything is changed. Keys and files
 * this version does not know are left out, so a backup can never write anything
 * else. A damaged part refuses the whole file: half a restore is worse than none.
 */
export function parseBackup(text: string): ParsedBackup {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    return { ok: false, reason: "notBackup" };
  }
  if (!isRecord(raw) || raw.app !== BACKUP_APP || typeof raw.format !== "number") return { ok: false, reason: "notBackup" };
  if (raw.format > BACKUP_FORMAT) return { ok: false, reason: "newer" };
  if (raw.format < 1 || !isRecord(raw.storage) || !isRecord(raw.files)) return { ok: false, reason: "damaged" };

  const storage: Record<string, string> = {};
  for (const key of BACKUP_KEYS) {
    const value = raw.storage[key];
    if (value === undefined) continue;
    if (typeof value !== "string") return { ok: false, reason: "damaged" };
    storage[key] = value;
  }
  if (storage["companion.settings"] !== undefined && !parsesAsJson(storage["companion.settings"])) return { ok: false, reason: "damaged" };

  const files: Record<string, string> = {};
  for (const name of BACKUP_FILES) {
    const value = raw.files[name];
    if (value === undefined) continue;
    if (typeof value !== "string" || !parsesAsJson(value)) return { ok: false, reason: "damaged" };
    files[name] = value;
  }

  const exported = typeof raw.exported === "string" ? new Date(raw.exported) : null;
  const version = typeof raw.version === "string" ? raw.version : "";
  const backup: Backup = {
    app: BACKUP_APP,
    format: raw.format,
    exported: exported && !Number.isNaN(exported.getTime()) ? exported.toISOString() : "",
    version,
    storage,
    files,
  };
  return {
    ok: true,
    backup,
    summary: {
      exported: backup.exported ? new Date(backup.exported) : null,
      version,
      setups: count(files["window-setups.json"], "list"),
      windows: count(files["window-positions.json"], "object"),
    },
  };
}

/**
 * Puts the web storage part of a backup in place. A key that is not in the backup
 * is removed, so you get back exactly what was exported (the default applies).
 * Gives back a function that undoes it; if it fails halfway (storage full), it has
 * undone itself already.
 */
export function restoreStorage(backup: Backup, store: KeyValueStore): () => void {
  const before = BACKUP_KEYS.map((key) => [key, store.getItem(key)] as const);
  const put = (key: string, value: string | null | undefined) => (value === null || value === undefined ? store.removeItem(key) : store.setItem(key, value));
  const undo = () => {
    // First make everything empty: then there is room for what was there.
    for (const [key] of before) store.removeItem(key);
    for (const [key, value] of before) put(key, value);
  };
  try {
    for (const key of BACKUP_KEYS) put(key, backup.storage[key]);
  } catch (e) {
    undo();
    throw e;
  }
  return undo;
}
