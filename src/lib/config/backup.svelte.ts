// Export and import of all settings from the configuration window (backup.ts, backup.rs).

import { invoke } from "@tauri-apps/api/core";
import { backupFileName, backupText, makeBackup, parseBackup, restoreStorage, type ParsedBackup } from "../backup";
import { buildInfo, versionLabel } from "../buildInfo";
import type { OpenedBackup } from "../coreTypes";
import { i18n } from "../i18n/i18n.svelte";
import { core } from "./core.svelte";

/** Carries the "imported" line over the reload that follows an import. Not kept after the app closes. */
const NOTICE_KEY = "backup-notice";

class SettingsBackup {
  /** Shown above the footer after an export or import. */
  notice = $state(sessionStorage.getItem(NOTICE_KEY) ?? "");
  /** A backup that was read and checked, waiting for "Replace". */
  pending = $state<{ name: string; parsed: Extract<ParsedBackup, { ok: true }> } | null>(null);

  constructor() {
    sessionStorage.removeItem(NOTICE_KEY);
  }

  async export() {
    core.error = "";
    this.notice = "";
    try {
      const files = await invoke<Record<string, string>>("read_settings_files");
      const now = new Date();
      const backup = makeBackup(localStorage, files, now, versionLabel(buildInfo));
      const name = await invoke<string | null>("save_backup", {
        text: backupText(backup),
        suggested: backupFileName(now),
        filter: i18n.t("backup.fileKind"),
      });
      if (name) this.notice = i18n.t("backup.exported", { name });
    } catch (e) {
      core.error = i18n.t("backup.exportFailed", { reason: String(e) });
    }
  }

  async import() {
    core.error = "";
    this.notice = "";
    try {
      const opened = await invoke<OpenedBackup | null>("open_backup", { filter: i18n.t("backup.fileKind") });
      if (!opened) return;
      const parsed = parseBackup(opened.text);
      if (!parsed.ok) {
        core.error = i18n.t(`backup.refused.${parsed.reason}`, { name: opened.name });
        return;
      }
      this.pending = { name: opened.name, parsed };
    } catch (e) {
      const reason = String(e);
      core.error = reason === "tooLarge" || reason === "notBackup" ? i18n.t("backup.refused.unreadable") : i18n.t("backup.importFailed", { reason });
    }
  }

  async confirm() {
    if (!this.pending) return;
    const { name, parsed } = this.pending;
    this.pending = null;
    core.busy = true;
    try {
      // First the web storage, so the windows that reload next read the new values.
      const undo = restoreStorage(parsed.backup, localStorage);
      try {
        // All the files or none (backup.rs).
        await invoke("apply_backup", { files: parsed.backup.files });
      } catch (e) {
        undo();
        throw e;
      }
    } catch (e) {
      core.busy = false;
      const reason = String(e);
      core.error = reason === "halfRestored" ? i18n.t("backup.halfRestored") : i18n.t("backup.importFailed", { reason });
      return;
    }
    try {
      sessionStorage.setItem(NOTICE_KEY, i18n.t("backup.imported", { name }));
    } catch {
      // Then without the line that says it worked.
    }
    // Everything on this page (settings, language, chosen setup) starts again from the backup.
    location.reload();
  }
}

export const backup = new SettingsBackup();
