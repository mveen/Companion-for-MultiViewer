// The settings store. Every window has its own copy; changes made in the
// configuration window reach the other windows through an event, and are
// saved so they are still there at the next start.
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { i18n } from "./i18n/i18n.svelte";
import { normalizeSettings, parseSettings, type Settings } from "./settings";

const STORAGE_KEY = "companion.settings";
const SETTINGS_EVENT = "settings-changed";
const LOCALE_EVENT = "locale-changed";

function read(): Settings {
  try {
    return parseSettings(localStorage.getItem(STORAGE_KEY));
  } catch {
    return parseSettings(null);
  }
}

class SettingsStore {
  value = $state<Settings>(read());

  /** The crash detection runs in the app itself, so it has to be told the saved duration. */
  private syncCrashSeconds() {
    void invoke("set_crash_display_seconds", { seconds: this.value.crashDisplaySeconds }).catch(() => {});
  }

  private syncSyncConfig() {
    const { syncEnabled: enabled, syncLead: lead } = this.value;
    void invoke("set_sync_config", { enabled, lead }).catch(() => {});
  }

  /** Starts listening for changes from other windows. Returns a function that stops again. */
  start(): () => void {
    // A window that is created later must not keep the values it was built with.
    this.value = read();
    this.syncCrashSeconds();
    this.syncSyncConfig();
    let alive = true;
    let stop: Array<() => void> = [];
    (async () => {
      const unlisten = await Promise.all([
        listen<unknown>(SETTINGS_EVENT, (e) => {
          this.value = normalizeSettings(e.payload);
        }),
        listen<string>(LOCALE_EVENT, (e) => i18n.setLocale(e.payload)),
      ]);
      if (!alive) unlisten.forEach((fn) => fn());
      else stop = unlisten;
    })().catch((e) => console.error("could not follow the settings", e));
    return () => {
      alive = false;
      stop.forEach((fn) => fn());
    };
  }

  /** Changes one or more settings, saves them and tells the other windows. */
  update(patch: Partial<Settings>) {
    this.value = normalizeSettings({ ...this.value, ...patch });
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(this.value));
    } catch {
      /* storage unavailable: the change still applies until the app closes */
    }
    this.syncCrashSeconds();
    this.syncSyncConfig();
    void emit(SETTINGS_EVENT, this.value);
  }

  /** Sends the current settings and language to the other windows (used when the configuration window opens). */
  broadcast() {
    void emit(SETTINGS_EVENT, this.value);
    void emit(LOCALE_EVENT, i18n.locale);
  }

  setLocale(next: string) {
    i18n.setLocale(next);
    void emit(LOCALE_EVENT, i18n.locale);
  }
}

export const settings = new SettingsStore();
