<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { emit, listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount, tick } from "svelte";
  import About from "../../lib/About.svelte";
  import Shortcuts from "../../lib/Shortcuts.svelte";
  import PitLossCircuits from "../../lib/PitLossCircuits.svelte";
  import { pitLossRows } from "../../lib/pitLossTable";
  import type { Registration, ShortcutAction } from "../../lib/shortcuts";
  import { shortcutLabel } from "../../lib/shortcuts";
  import type { MessageKey } from "../../lib/i18n/core";
  import UpdateBar from "../../lib/UpdateBar.svelte";
  import { updater } from "../../lib/updater.svelte";
  import { FOOTER_ICONS, MOVE_ICON, TILE_ICONS } from "../../lib/configIcons";
  import { buildInfo, builtAtLabel, sourceLabel, versionLabel } from "../../lib/buildInfo";
  import { bulkTargets, runBulk, type BulkAction } from "../../lib/bulk";
  import { LOCALE_NAMES, SUPPORTED_LOCALES } from "../../lib/i18n/core";
  import { formatClock, formatDateTime } from "../../lib/i18n/format";
  import { backupFileName, backupText, makeBackup, parseBackup, restoreStorage, type ParsedBackup } from "../../lib/backup";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import "../../lib/theme.css";
  import "@fontsource/lexend/400.css";
  import "@fontsource/lexend/500.css";
  import "@fontsource/lexend/600.css";
  import { driverSlot, findSetup, PROFILE_KINDS, USEFUL_IN, USEFUL_ORDER, WINDOW_ORDER, type WindowRow, autoStatus, dataIssueBar, readDataIssues, readHandled, readSessionType, readSetups, syncChip, tileState, tileTone, type ProfileKind, type SetupSummary, type TileState } from "../../lib/configView";
  import { ALLOCATION_MAX, APPEARANCES, type Appearance } from "../../lib/settings";
  import { DRY, type Dry } from "../../lib/weekend";
  import { CIRCUITS } from "../../lib/radar/circuits";
  import { RANGES_KM } from "../../lib/radar/geo";
  import {
    BATTLE_LIMITS,
    CRASH_SECONDS_MAX,
    CRASH_SECONDS_MIN,
    DEFAULT_SETTINGS,
    DISPLAY_SECONDS_MAX,
    DISPLAY_SECONDS_MIN,
    JUMP_SECONDS_MAX,
    JUMP_SECONDS_MIN,
    QUALI_ROWS_MAX,
    QUALI_ROWS_MIN,
    PIT_LOSS_MAX,
    PIT_LOSS_MIN,
    LOSS_SHARE_MIN,
    LOSS_SHARE_MAX,
    LOSS_SHARE_STEP,
    PIT_LOSS_STEP,
  } from "../../lib/settings";
  import type { BattleRules } from "../../lib/race";
  import { settings } from "../../lib/settings.svelte";
  import { followsWindow, TEXT_SIZE_MAX, TEXT_SIZE_MIN } from "../../lib/textSize";
  import { DRIVER_SLOTS } from "../../lib/settings";

  const WINDOWS = ["racecontrol", "sectors", "crash", "radar", "moments", "missed", "battles", "quali", "potential", "pits", "tyres", "longruns", "crossover", "director"] as const;
  type CardLabel = (typeof WINDOWS)[number];
  type WindowLabel = CardLabel | `driver${number}`;
  const RULES = Object.keys(DEFAULT_SETTINGS.battle) as (keyof BattleRules)[];

  let visible = $state<Record<string, boolean>>({});
  let placing = $state<string[]>([]);
  let onTop = $state<Record<string, boolean>>({});
  let error = $state("");
  let busy = $state(false);
  let setups = $state<SetupSummary[]>([]);
  /** Only once the setups are known may one open by itself (else a fresh start would skip it). */
  let setupsLoaded = $state(false);
  /** The setup in the list: the one opened last, by hand or by itself. Kept for the next start. */
  const LAST_SETUP_KEY = "companion.lastSetup";
  let chosen = $state(localStorage.getItem(LAST_SETUP_KEY) ?? "");
  /** The line below the list: saving under a name, or making sure about deleting. */
  let mode = $state<"none" | "save" | "delete">("none");
  let saveName = $state("");
  let saveSession = $state<ProfileKind | "">("");
  /** Shown for a moment after saving. */
  let justSaved = $state("");
  let savedTimer: ReturnType<typeof setTimeout> | undefined;
  /** The settings, or the About view (from the button below or the app menu). */
  let view = $state<"settings" | "about" | "shortcuts" | "pitLoss">("settings");

  // ---- Global keyboard shortcuts (shortcuts.ts, shortcuts.rs) ----
  /** Per action: did the app manage to register it? */
  let registration = $state<Partial<Record<ShortcutAction, Registration>>>({});
  /** While keys are being recorded the app lets go of all shortcuts, so the keys reach the page. */
  let recordingKeys = $state(false);
  /** The last action from a shortcut or the Playback menu. */
  let lastShortcut = $state<{ text: string; tone: "ok" | "warn" | "busy" } | null>(null);
  /** Only a change in the keys or the lead-in registers again (not every other setting). */
  const shortcutConfig = $derived(JSON.stringify([recordingKeys ? {} : settings.value.shortcuts, settings.value.skipLeadIn]));
  $effect(() => {
    const [shortcuts, leadIn] = JSON.parse(shortcutConfig) as [Record<string, string>, number];
    const recording = recordingKeys;
    void invoke<Partial<Record<ShortcutAction, Registration>>>("set_shortcuts", { shortcuts, leadIn })
      .then((r) => {
        if (!recording) registration = r;
      })
      .catch(() => {});
  });

  type ShortcutEvent = { action: ShortcutAction; state: "running" | "done" | "failed"; detail?: string | null; error?: string };
  const SHORTCUT_ERRORS = ["noRedFlag", "live", "noPlayers", "noReturn", "noOverlays", "notFound", "cancelled", "busy", "timingDidNotFollow", "noClock", "notStartedYet"];
  function describeShortcut(e: ShortcutEvent): { text: string; tone: "ok" | "warn" | "busy" } {
    const name = i18n.t(`shortcuts.action.${e.action}` as MessageKey);
    if (e.state === "running") return { text: i18n.t("shortcuts.last.running", { name }), tone: "busy" };
    if (e.state === "failed") {
      const code = e.error ?? "";
      const reason = SHORTCUT_ERRORS.includes(code)
        ? i18n.t(`shortcuts.error.${code}` as MessageKey)
        : i18n.t("shortcuts.error.other", { detail: code });
      return { text: i18n.t("shortcuts.last.failed", { name, reason }), tone: "warn" };
    }
    if (e.detail && ["paused", "resumed", "hidden", "shown", "cancelling", "away", "back"].includes(e.detail)) {
      return { text: i18n.t(`shortcuts.last.${e.detail}` as MessageKey), tone: "ok" };
    }
    return { text: i18n.t("shortcuts.last.done", { name }), tone: "ok" };
  }

  // ---- Export and import of all settings (backup.ts, backup.rs) ----
  /** Carries the "imported" line over the reload that follows an import. Not kept after the app closes. */
  const NOTICE_KEY = "backup-notice";
  /** Shown above the footer after an export or import. */
  let notice = $state(sessionStorage.getItem(NOTICE_KEY) ?? "");
  sessionStorage.removeItem(NOTICE_KEY);
  /** A backup that was read and checked, waiting for "Replace". */
  let pending = $state<{ name: string; parsed: Extract<ParsedBackup, { ok: true }> } | null>(null);
  let confirmEl = $state<HTMLDialogElement>();

  $effect(() => {
    if (pending && confirmEl && !confirmEl.open) confirmEl.showModal();
    if (!pending && confirmEl?.open) confirmEl.close();
  });

  async function exportSettings() {
    error = "";
    notice = "";
    try {
      const files = await invoke<Record<string, string>>("read_settings_files");
      const now = new Date();
      const backup = makeBackup(localStorage, files, now, versionLabel(buildInfo));
      const name = await invoke<string | null>("save_backup", {
        text: backupText(backup),
        suggested: backupFileName(now),
        filter: i18n.t("backup.fileKind"),
      });
      if (name) notice = i18n.t("backup.exported", { name });
    } catch (e) {
      error = i18n.t("backup.exportFailed", { reason: String(e) });
    }
  }

  async function importSettings() {
    error = "";
    notice = "";
    try {
      const opened = await invoke<{ name: string; text: string } | null>("open_backup", { filter: i18n.t("backup.fileKind") });
      if (!opened) return;
      const parsed = parseBackup(opened.text);
      if (!parsed.ok) {
        error = i18n.t(`backup.refused.${parsed.reason}`, { name: opened.name });
        return;
      }
      pending = { name: opened.name, parsed };
    } catch (e) {
      const reason = String(e);
      error = reason === "tooLarge" || reason === "notBackup" ? i18n.t("backup.refused.unreadable") : i18n.t("backup.importFailed", { reason });
    }
  }

  async function confirmImport() {
    if (!pending) return;
    const { name, parsed } = pending;
    pending = null;
    busy = true;
    try {
      // First the web storage, so the windows that reload next read the new values.
      restoreStorage(parsed.backup, localStorage);
      await invoke("apply_backup", { files: parsed.backup.files });
      sessionStorage.setItem(NOTICE_KEY, i18n.t("backup.imported", { name }));
      // Everything on this page (settings, language, chosen setup) starts again from the backup.
      location.reload();
    } catch (e) {
      busy = false;
      error = i18n.t("backup.importFailed", { reason: String(e) });
    }
  }

  function showView(next: "settings" | "about" | "shortcuts" | "pitLoss") {
    view = next;
    window.scrollTo({ top: 0 });
  }

  async function refresh() {
    try {
      visible = await invoke<Record<string, boolean>>("overlay_visibility");
      placing = await invoke<string[]>("placing_state");
      onTop = await invoke<Record<string, boolean>>("on_top_state");
      setups = readSetups(await invoke("setups_state"));
      setupsLoaded = true;
    } catch (e) {
      error = String(e);
    }
  }

  async function toggleWindow(label: WindowLabel) {
    error = "";
    try {
      // Opening the race control or crash window starts it in placing mode:
      // visible, with its own controls, until you lock it (Esc or Done). A click on
      // a locked window unlocks it again.
      await invoke("set_overlay_visible", { label, visible: !visible[label] });
    } catch (e) {
      error = String(e);
    }
    await refresh();
  }

  /** Move or resize an open window again: it gets its yellow frame back until you press Done. */
  async function place(label: WindowLabel) {
    error = "";
    try {
      await invoke("set_placing", { label, placing: true });
    } catch (e) {
      error = String(e);
    }
    await refresh();
  }

  async function all(action: BulkAction) {
    error = "";
    busy = true;
    try {
      await refresh();
      const errors = await runBulk(action, { visible, placing }, invoke, emptySlots);
      if (errors.length > 0) error = errors.join("; ");
      // Each opened window takes the keyboard; give it back, so "Lock all" is one click.
      if (action === "open") await getCurrentWindow().setFocus();
    } catch (e) {
      error = String(e);
    } finally {
      await refresh();
      busy = false;
    }
  }

  function remember(name: string) {
    chosen = name;
    localStorage.setItem(LAST_SETUP_KEY, name);
  }

  async function openSetup(name: string, auto = false) {
    if (!name) return;
    error = "";
    busy = true;
    try {
      await invoke("open_setup", { name });
      remember(name);
    } catch (e) {
      error = String(e);
    } finally {
      await refresh();
      busy = false;
    }
  }

  /** "Save…": fill in the chosen setup, so updating it is one click. */
  function startSaving() {
    error = "";
    const current = findSetup(setups, chosen);
    saveName = current?.name ?? "";
    saveSession = current?.session ?? "";
    mode = "save";
  }

  async function saveSetup() {
    error = "";
    const name = saveName.trim();
    if (!name) return;
    try {
      await invoke("save_setup", { name, session: saveSession || null });
      remember(findSetup(setups, name)?.name ?? name);
      await refresh();
      remember(findSetup(setups, name)?.name ?? name);
      mode = "none";
      justSaved = name;
      clearTimeout(savedTimer);
      savedTimer = setTimeout(() => (justSaved = ""), 2500);
    } catch (e) {
      const reason = String(e);
      error = reason === "noWindows" ? i18n.t("config.setup.saveFirst") : reason === "noName" ? i18n.t("config.setup.nameFirst") : reason;
    }
  }

  async function deleteSetup() {
    error = "";
    try {
      await invoke("delete_setup", { name: chosen });
      remember("");
    } catch (e) {
      error = String(e);
    }
    mode = "none";
    await refresh();
  }

  // A new session in MultiViewer opens its setup by itself, once per session. Only a
  // setup that really opened counts: marking or saving one later still opens it. The
  // handled session survives a reload of this window (sessionStorage), not a restart.
  const HANDLED_KEY = "companion.setupSession";
  let handled = $state(readHandled(sessionStorage.getItem(HANDLED_KEY)));
  const auto = $derived(
    setupsLoaded ? autoStatus(readSessionType(live.sessionType), handled, settings.value.autoProfile, setups) : ({ state: "waiting" } as const),
  );
  $effect(() => {
    if (auto.state !== "open" || busy) return;
    const session = readSessionType(live.sessionType);
    if (!session) return;
    handled = { id: session.id, name: auto.name };
    sessionStorage.setItem(HANDLED_KEY, JSON.stringify(handled));
    void openSetup(auto.name, true);
  });

  const chosenSetup = $derived(findSetup(setups, chosen));
  const saveReplaces = $derived(findSetup(setups, saveName) !== undefined);

  function setupLabel(s: SetupSummary): string {
    const parts = [s.name];
    if (s.session) parts.push(i18n.t(`config.profile.${s.session}`));
    let text = parts.join(" · ");
    if (!s.screensMatch) text += ` (${i18n.t("config.setup.otherScreens")})`;
    return text;
  }

  function windowName(label: string): string {
    const slot = driverSlot(label);
    return slot === null ? i18n.t(`config.window.${label as CardLabel}`) : `${i18n.t("config.window.driver")} ${slot}`;
  }

  onMount(() => {
    const stopLive = live.start();
    const stopSettings = settings.start();
    void refresh();
    let alive = true;
    let stopDone: (() => void) | undefined;
    let stopOnTop: (() => void) | undefined;
    let stopVisibility: (() => void) | undefined;
    let stopSetups: (() => void) | undefined;
    let stopAbout: (() => void) | undefined;
    let stopUpdates: (() => void) | undefined;
    let stopExport: (() => void) | undefined;
    let stopImport: (() => void) | undefined;
    let stopShortcuts: (() => void) | undefined;
    let stopShortcut: (() => void) | undefined;
    // Playback > Keyboard Shortcuts… in the app menu.
    void listen("show-shortcuts", () => showView("shortcuts")).then((unlisten) => {
      if (alive) stopShortcuts = unlisten;
      else unlisten();
    });
    // What a shortcut (or the Playback menu) just did.
    void listen<ShortcutEvent>("shortcut", (e) => (lastShortcut = describeShortcut(e.payload))).then((unlisten) => {
      if (alive) stopShortcut = unlisten;
      else unlisten();
    });
    // "About Companion" in the app menu shows this window with the About view.
    void listen("show-about", () => showView("about")).then((unlisten) => {
      if (alive) stopAbout = unlisten;
      else unlisten();
    });
    // "Check for Updates…" in the app menu: always, also when the check at startup is off.
    void listen("check-updates", () => void updater.look(true)).then((unlisten) => {
      if (alive) stopUpdates = unlisten;
      else unlisten();
    });
    // File > Export Settings… / Import Settings… in the app menu.
    void listen("export-settings", () => void exportSettings()).then((unlisten) => {
      if (alive) stopExport = unlisten;
      else unlisten();
    });
    void listen("import-settings", () => {
      showView("settings");
      void importSettings();
    }).then((unlisten) => {
      if (alive) stopImport = unlisten;
      else unlisten();
    });
    // At startup: only a found update shows up; installing waits for the user.
    if (settings.value.checkUpdates) void updater.look(false);
    // Cmd+W closes a window without the configuration window being involved.
    void listen("overlay-visibility", () => void refresh()).then((unlisten) => {
      if (alive) stopVisibility = unlisten;
      else unlisten();
    });
    void listen("setups-changed", () => void refresh()).then((unlisten) => {
      if (alive) stopSetups = unlisten;
      else unlisten();
    });
    void listen("on-top-changed", () => void refresh()).then((unlisten) => {
      if (alive) stopOnTop = unlisten;
      else unlisten();
    });
    // A window that was locked or closed on its own changes the Open/Close buttons.
    void listen("placing-changed", () => void refresh()).then((unlisten) => {
      if (alive) stopDone = unlisten;
      else unlisten();
    });
    // Overlay windows load at startup: give them the saved settings and language.
    settings.broadcast();
    return () => {
      alive = false;
      stopDone?.();
      stopOnTop?.();
      stopVisibility?.();
      stopSetups?.();
      stopAbout?.();
      stopUpdates?.();
      stopExport?.();
      stopImport?.();
      stopShortcuts?.();
      stopShortcut?.();
      clearTimeout(savedTimer);
      stopLive();
      stopSettings();
    };
  });

  // Typing a number or pressing − / +: the settings store keeps it within its limits.
  function setDisplaySeconds(value: number) {
    if (Number.isFinite(value)) settings.update({ raceControlDisplaySeconds: value });
  }

  function setCrashSeconds(value: number) {
    if (Number.isFinite(value)) settings.update({ crashDisplaySeconds: value });
  }

  // A driver window without a driver has nothing to show: "Show all" skips it.
  const emptySlots = $derived(settings.value.drivers.flatMap((n, i) => (n ? [] : [`driver${i + 1}`])));
  const cars = $derived([...(live.field?.cars ?? [])].sort((a, b) => Number(a.number) - Number(b.number)));
  const driversShown = $derived(settings.value.drivers.some((_, i) => visible[`driver${i + 1}`]));

  function setDriver(slot: number, number: string) {
    settings.update({ drivers: settings.value.drivers.map((n, i) => (i === slot ? number : n)) });
  }

  function setFollows(kind: string, value: boolean) {
    settings.update({ textFollowsWindow: { ...settings.value.textFollowsWindow, [kind]: value } });
  }

  function setAllocation(kind: "normal" | "sprint", compound: Dry, n: number) {
    if (!Number.isFinite(n)) return;
    const current = settings.value.tyreAllocation;
    settings.update({ tyreAllocation: { ...current, [kind]: { ...current[kind], [compound]: n } } });
  }

  function setRule(key: keyof BattleRules, value: number) {
    if (Number.isFinite(value)) settings.update({ battle: { ...settings.value.battle, [key]: value } });
  }

  const syncText = $derived.by(() => {
    const s = live.sync;
    if (!settings.value.syncEnabled) return i18n.t("sync.off");
    if (!s) return i18n.t("status.connecting");
    const lead = s.following ?? s.lead;
    const instead =
      s.following && s.following.trim().toUpperCase() !== s.lead.trim().toUpperCase()
        ? ` ${i18n.t("sync.instead", { lead: s.lead, following: s.following })}`
        : "";
    if (s.state === "ready") {
      const key = s.followers === 0 ? "sync.readyAlone" : s.followers === 1 ? "sync.readyOne" : "sync.ready";
      return i18n.t(key, { n: s.followers, lead }) + instead;
    }
    return i18n.t(`sync.${s.state}`, { lead }) + instead;
  });
  const lastSync = $derived(
    live.sync?.lastSync
      ? i18n.t("sync.last", { time: formatClock(live.sync.lastSync, i18n.locale, { seconds: true }) })
      : "",
  );
  const leadOptions = $derived([...new Set([settings.value.syncLead, "F1 LIVE", ...(live.sync?.titles ?? [])])]);

  async function syncNow() {
    error = "";
    try {
      await invoke("sync_now");
    } catch (e) {
      if (String(e) !== "noPlayers") error = String(e);
    }
  }

  const anyPlacing = $derived(placing.length > 0);
  const arrangeDisabled = $derived(busy || bulkTargets("arrange", { visible, placing }).length === 0);

  const circuitOptions = [...CIRCUITS].sort((a, b) => a.name.localeCompare(b.name));

  // Lets you see (and size) the race control window without waiting for a real message.
  function showTestMessage() {
    void emit("raceControl", {
      utc: "",
      lap: 6,
      message: "FIA STEWARDS: CAR 43 (COL) TIME 1:29.772 DELETED - TRACK LIMITS AT TURN 3 LAP 6 15:41:36",
      kind: "lapTimeDeleted",
      drivers: [{ number: "43", tla: "COL", colour: "#2293D1" }],
    });
  }

  // Which build is running, so you can tell branches and PRs apart while testing.
  const buildSource = $derived(sourceLabel(buildInfo, i18n.t("config.build.localChanges")));
  const buildDate = $derived(builtAtLabel(buildInfo, i18n.locale));

  // ---- Overview + details layout ----

  type Tile = CardLabel | "driver";
  const TILES: readonly Tile[] = WINDOW_ORDER;
  // Every window must have its row: this fails to type-check when one is missing.
  const _everyTileHasARow = (t: Tile): WindowRow => t;
  /** The tile whose settings the panel shows. */
  let selected = $state<Tile>("racecontrol");
  let detailsEl = $state<HTMLElement>();

  /** In a narrow window the panel sits right below the chosen tile: bring it into view. */
  async function select(tile: Tile) {
    selected = tile;
    await tick();
    if (window.matchMedia("(max-width: 760px)").matches) detailsEl?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }

  /**
   * Where the panel goes in a narrow window: right after the chosen row.
   * Rows have the even places, so this is an odd one.
   */
  const detailsOrder = $derived(TILES.indexOf(selected) * 2 + 1);
  const driverSwitchTitle = $derived(settings.value.drivers.some((n) => n) ? "" : i18n.t("config.driver.pickFirst"));

  const driverLabels = $derived(settings.value.drivers.map((_, i) => `driver${i + 1}`));
  const driversVisible = $derived(driverLabels.filter((l) => visible[l]).length);

  function stateOf(tile: Tile): TileState {
    if (tile !== "driver") return tileState(tile, visible, placing, onTop);
    // The driver tile sums up its windows: the state that needs the user most wins.
    const states = driverLabels.map((l) => tileState(l, visible, placing, onTop));
    return (["moving", "covered", "shown"] as const).find((st) => states.includes(st)) ?? "hidden";
  }

  /**
   * The switch of the "My driver" tile: hides every driver window that is shown, or
   * shows every one that has a driver. Without any driver it shows the driver
   * settings, where you choose one.
   */
  async function toggleDrivers() {
    const on = driversVisible > 0;
    const targets = on ? driverLabels.filter((l) => visible[l]) : driverLabels.filter((_, i) => settings.value.drivers[i]);
    if (targets.length === 0) {
      await select("driver");
      return;
    }
    error = "";
    try {
      for (const label of targets) await invoke("set_overlay_visible", { label, visible: !on });
    } catch (e) {
      error = String(e);
    }
    await refresh();
  }

  const shownCount = $derived(WINDOWS.filter((l) => visible[l]).length + (driversVisible > 0 ? 1 : 0));

  const chip = $derived(syncChip(settings.value.syncEnabled, live.sync?.state));
  const syncWarn = $derived(settings.value.syncEnabled && chip.tone === "warn");
  /** The one status line under the title: MultiViewer first, then keeping in sync. */
  const dataBar = $derived(dataIssueBar(readDataIssues(live.dataIssues)));
  const bar = $derived.by(() => {
    const c = live.connection;
    // MultiViewer answers, but not as Companion expects: say so instead of letting windows go quiet.
    if (dataBar) {
      const parts = dataBar.parts.map((key) => i18n.t(key)).join(", ");
      return { tone: "warn", title: i18n.t(dataBar.title), detail: i18n.t(dataBar.detail, { parts }) };
    }
    if (c?.kind === "disconnected") return { tone: "warn", title: i18n.t("status.waiting"), detail: i18n.t("config.bar.waiting") };
    if (c?.kind === "waitingForSession") return { tone: "warn", title: i18n.t("status.noSession"), detail: i18n.t("config.bar.noSession") };
    if (c?.kind !== "connected") return { tone: "off", title: i18n.t("status.connecting"), detail: "" };
    return { tone: syncWarn ? "warn" : "ok", title: i18n.t("config.status.connected"), detail: i18n.t(chip.key) };
  });
  const mvConnected = $derived(live.connection?.kind === "connected");
  const canSyncNow = $derived(!!live.sync && ["ready", "paused", "failed"].includes(live.sync.state));

  // Light or dark: "auto" follows macOS, which the web view reports as prefers-color-scheme.
  let systemLight = $state(false);
  const theme = $derived(settings.value.appearance === "auto" ? (systemLight ? "light" : "dark") : settings.value.appearance);
  $effect(() => {
    const query = window.matchMedia("(prefers-color-scheme: light)");
    systemLight = query.matches;
    const onChange = (e: MediaQueryListEvent) => (systemLight = e.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  });
  $effect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.style.colorScheme = theme;
  });

  function setAppearance(appearance: Appearance) {
    settings.update({ appearance });
  }

  // "Always on top" van dit configuratievenster zelf: dezelfde keuze als de
  // menuregel, nu ook hier als schakelaar. Standaard staat het aan.
  async function setOnTop(on: boolean) {
    error = "";
    try {
      await invoke("set_on_top", { label: "config", on });
    } catch (e) {
      error = String(e);
    }
    await refresh();
  }
</script>

{#snippet toggle(on: boolean, label: string, onclick: () => void, disabled: boolean = false, labelledby: string = "", title: string = "")}
  <button
    class="switch"
    class:on
    role="switch"
    aria-checked={on}
    aria-label={labelledby ? undefined : label}
    aria-labelledby={labelledby || undefined}
    title={title || undefined}
    {disabled}
    {onclick}
  >
    <span class="knob"></span>
  </button>
{/snippet}

{#snippet stepper(id: string, text: string, value: number, min: number, max: number, set: (n: number) => void, step: number = 1, unit: string = "")}
  <div class="stepper" role="group" aria-labelledby={id}>
    <button type="button" aria-label={i18n.t("config.decrease")} disabled={value <= min} onclick={() => set(value - step)}>−</button>
    <input type="number" {min} {max} {step} {value} aria-labelledby={id} onchange={(e) => set(e.currentTarget.valueAsNumber)} />
    {#if unit}<span class="unit" aria-hidden="true">{unit}</span>{/if}
    <button type="button" aria-label={i18n.t("config.increase")} disabled={value >= max} onclick={() => set(value + step)}>+</button>
  </div>
{/snippet}

{#snippet stepRow(id: string, text: string, value: number, min: number, max: number, set: (n: number) => void, step: number = 1)}
  <div class="row">
    <span id={id}>{text}</span>
    {@render stepper(id, text, value, min, max, set, step)}
  </div>
{/snippet}

{#snippet textMode(kind: string)}
  {@const follows = followsWindow(settings.value.textFollowsWindow, kind)}
  <div class="row text-mode">
    <div class="row-line">
      <span id="t-{kind}">{i18n.t("text.title")}</span>
      <div class="segmented" role="group" aria-labelledby="t-{kind}">
        <button aria-pressed={follows} onclick={() => setFollows(kind, true)}>{i18n.t("config.textMode.follow")}</button>
        <button aria-pressed={!follows} onclick={() => setFollows(kind, false)}>{i18n.t("config.textMode.fixedShort")}</button>
      </div>
    </div>
    {#if !follows}
      <div class="sub-row">
        <span id="ts-{kind}">{i18n.t("config.textMode.size")}</span>
        {@render stepper(`ts-${kind}`, "", settings.value.textSize, TEXT_SIZE_MIN, TEXT_SIZE_MAX, (n) => Number.isFinite(n) && settings.update({ textSize: n }), 1, "px")}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet usefulChips(tile: WindowRow)}
  {@const kinds = USEFUL_IN[tile]}
  <span class="chips" title={i18n.t("config.useful.summary", { list: kinds.map((k) => i18n.t(`config.profile.${k}`)).join(", ") })}>
    {#each USEFUL_ORDER as kind (kind)}
      <span class="chip" class:on={kinds.includes(kind)}>{i18n.t(`config.useful.short.${kind}`)}</span>
    {/each}
  </span>
{/snippet}

{#snippet stateLine(st: TileState, text: string = "")}
  <span class="state {tileTone(st)}"><span class="dot"></span><span class="label">{text || i18n.t(`config.state.${st}`)}</span></span>
{/snippet}

{#snippet icon(d: string, size: number)}
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path {d} /></svg>
{/snippet}

{#snippet chevron()}
  <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
{/snippet}

{#snippet flag(locale: string)}
  <svg class="flag" width="24" height="16" viewBox="0 0 24 16" aria-hidden="true">
    <clipPath id="flag-clip"><rect width="24" height="16" rx="2.5" /></clipPath>
    <g clip-path="url(#flag-clip)">
      {#if locale === "nl"}
        <rect width="24" height="5.34" fill="#ae1c28" />
        <rect y="5.33" width="24" height="5.34" fill="#ffffff" />
        <rect y="10.66" width="24" height="5.34" fill="#21468b" />
      {:else}
        <!-- United Kingdom: the app's English is British English. -->
        <rect width="24" height="16" fill="#012169" />
        <path d="M0 0L24 16M24 0L0 16" stroke="#ffffff" stroke-width="3.2" />
        <path d="M0 0L24 16M24 0L0 16" stroke="#c8102e" stroke-width="1.1" />
        <path d="M12 0v16M0 8h24" stroke="#ffffff" stroke-width="5" />
        <path d="M12 0v16M0 8h24" stroke="#c8102e" stroke-width="3" />
      {/if}
    </g>
    <rect x="0.5" y="0.5" width="23" height="15" rx="2" fill="none" stroke="rgba(0,0,0,0.25)" />
  </svg>
{/snippet}

{#snippet pickDriver(value: string, labelledby: string, onchange: (number: string) => void, none: string)}
  <div class="select">
    <select aria-labelledby={labelledby} {value} onchange={(e) => onchange(e.currentTarget.value)}>
      <option value="">{none}</option>
      {#if value && !cars.some((c) => c.number === value)}
        <option {value}>#{value}</option>
      {/if}
      {#each cars as c (c.number)}
        <option value={c.number}>#{c.number} {c.name || c.tla}</option>
      {/each}
    </select>
  </div>
{/snippet}

<main>
  <header>
    <img class="logo" src="/app-icon.png" alt="" width="44" height="44" />
    <h1>{i18n.t("config.title")}</h1>
    <div class="segmented icons" role="group" aria-label={i18n.t("config.appearance")}>
      {#each APPEARANCES as a (a)}
        {@const name = i18n.t(`config.appearance.${a}`)}
        <button
          aria-pressed={settings.value.appearance === a}
          aria-label={i18n.t("config.appearance.pick", { name })}
          title={a === "auto" ? `${name}: ${i18n.t("config.appearance.autoHint")}` : name}
          onclick={() => setAppearance(a)}
        >
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            {#if a === "auto"}
              <path d="M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z" /><path d="M12 3a9 9 0 0 1 0 18z" fill="currentColor" stroke="none" />
            {:else if a === "dark"}
              <path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z" />
            {:else}
              <path d="M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
            {/if}
          </svg>
        </button>
      {/each}
    </div>
    <label
      class="on-top"
      title={onTop.config === false ? i18n.t("config.notOnTop") : i18n.t("menu.alwaysOnTop")}
    >
      <span id="on-top">{i18n.t("menu.alwaysOnTop")}</span>
      {@render toggle(onTop.config !== false, "", () => void setOnTop(onTop.config === false), false, "on-top")}
    </label>
    <label class="language" title={i18n.t("config.language")}>
      {@render flag(i18n.locale)}
      {@render chevron()}
      <!-- The real list of languages, invisible on top of the flag: the menu is the system's own. -->
      <select aria-label={i18n.t("config.languageNow", { name: LOCALE_NAMES[i18n.locale] })} value={i18n.locale} onchange={(e) => settings.setLocale(e.currentTarget.value)}>
        {#each SUPPORTED_LOCALES as locale (locale)}
          <option value={locale}>{LOCALE_NAMES[locale]}</option>
        {/each}
      </select>
    </label>
  </header>

  <UpdateBar />

  {#if view === "pitLoss"}
  <PitLossCircuits onback={() => showView("settings")} />
  {:else if view === "about"}
  <About onback={() => showView("settings")} />
  {:else if view === "shortcuts"}
  <Shortcuts onback={() => showView("settings")} {registration} last={lastShortcut} onrecording={(on) => (recordingKeys = on)} />
  {:else}
  <p class="bar {bar.tone}" role="status">
    <span class="dot"></span>
    <span><b>{bar.title}.</b>{#if bar.detail}{" "}{bar.detail}{/if}</span>
    {#if dataBar}<button class="link bar-action" onclick={() => void updater.look(true)}>{i18n.t("update.checkNow")}</button>{/if}
  </p>

  <div class="top">
    <section class="panel setups" aria-labelledby="setup-title">
      <div class="setup-row">
        <h2 id="setup-title" title={i18n.t("config.setup.hint")}>{i18n.t("config.setup")}</h2>
        <div class="select setup-select">
          <select aria-labelledby="setup-title" value={chosenSetup?.name ?? ""} onchange={(e) => { chosen = e.currentTarget.value; mode = "none"; }}>
            <option value="" disabled>{setups.length === 0 ? i18n.t("config.setup.none") : i18n.t("config.setup.pick")}</option>
            {#each setups as s (s.name)}
              <option value={s.name}>{setupLabel(s)}</option>
            {/each}
          </select>
        </div>
        <div class="group">
          <button class="primary" disabled={busy || !chosenSetup} onclick={() => openSetup(chosen)}>{i18n.t("config.setup.open")}</button>
          <button class="ghost" class:active={mode === "save" || justSaved !== ""} disabled={busy} title={shownCount === 0 ? i18n.t("config.setup.saveFirst") : undefined} onclick={startSaving}>
            {justSaved ? `✓ ${i18n.t("config.setup.saved")}` : i18n.t("config.setup.saveAs")}
          </button>
          <button class="ghost icon" disabled={busy || !chosenSetup} aria-label={i18n.t("config.setup.delete")} title={i18n.t("config.setup.delete")} onclick={() => (mode = "delete")}>
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" /></svg>
          </button>
        </div>
      </div>

      {#if mode === "save"}
        <form class="setup-row sub" onsubmit={(e) => { e.preventDefault(); void saveSetup(); }}>
          <label for="setup-name">{i18n.t("config.setup.name")}</label>
          <!-- svelte-ignore a11y_autofocus -->
          <input id="setup-name" class="text" type="text" maxlength="60" autofocus placeholder={i18n.t("config.setup.namePlaceholder")} bind:value={saveName} />
          <div class="select session-select">
            <select aria-label={i18n.t("config.setup.session")} title={i18n.t("config.setup.autoHint")} bind:value={saveSession}>
              <option value="">{i18n.t("config.setup.anySession")}</option>
              {#each PROFILE_KINDS as kind (kind)}
                <option value={kind}>{i18n.t("config.setup.forSession", { session: i18n.t(`config.profile.${kind}`) })}</option>
              {/each}
            </select>
          </div>
          <div class="group">
            <button class="primary" type="submit" disabled={!saveName.trim() || shownCount === 0}>{saveReplaces ? i18n.t("config.setup.replace") : i18n.t("config.setup.save")}</button>
            <button class="ghost" type="button" onclick={() => (mode = "none")}>{i18n.t("config.setup.cancel")}</button>
          </div>
        </form>
        <p class="muted">{shownCount === 0 ? i18n.t("config.setup.saveFirst") : i18n.t("config.setup.saveHint")}</p>
      {:else if mode === "delete" && chosenSetup}
        <div class="setup-row sub">
          <span>{i18n.t("config.setup.deleteAsk", { name: chosenSetup.name })}</span>
          <div class="group">
            <button class="ghost danger" onclick={deleteSetup}>{i18n.t("config.setup.delete")}</button>
            <button class="ghost" onclick={() => (mode = "none")}>{i18n.t("config.setup.cancel")}</button>
          </div>
        </div>
      {/if}

      <div class="line" title={i18n.t("config.setup.autoHint")}>
        <span id="setup-auto">{i18n.t("config.setup.auto")}</span>
        {@render toggle(settings.value.autoProfile, "", () => settings.update({ autoProfile: !settings.value.autoProfile }), false, "setup-auto")}
      </div>
      {#if mode === "none" && chosenSetup}
        <p class="muted">{chosenSetup.windows.map(windowName).join(", ")}</p>
      {/if}
      {#if auto.state !== "off"}
        {@const session = "kind" in auto ? i18n.t(`config.profile.${auto.kind}`) : ""}
        <p class="say" class:ok={auto.state === "open" || auto.state === "opened"} class:warn={auto.state === "unmarked" || auto.state === "otherScreens"} role="status">
          <span class="dot"></span>
          <span>
            {#if auto.state === "waiting"}{i18n.t("config.setup.autoWaiting")}
            {:else if auto.state === "open" || auto.state === "opened"}{i18n.t("config.setup.autoOpened", { session, name: auto.name })}
            {:else if auto.state === "unmarked"}{i18n.t("config.setup.autoUnmarked", { session })}
            {:else}{i18n.t("config.setup.autoOtherScreens", { session })}{/if}
          </span>
        </p>
      {/if}
    </section>

    <section class="panel sync" aria-labelledby="sync-title">
      <div class="sync-head">
        {@render toggle(settings.value.syncEnabled, "", () => settings.update({ syncEnabled: !settings.value.syncEnabled }), false, "sync-title")}
        <div class="grow">
          <h2 id="sync-title">{i18n.t("sync.title")}</h2>
          <p class="muted">{i18n.t("sync.hint")}</p>
        </div>
      </div>
      <div class="setup-row">
        <label for="s-lead">{i18n.t("sync.lead")}</label>
        <div class="select lead-select">
          <select id="s-lead" value={settings.value.syncLead} onchange={(e) => settings.update({ syncLead: e.currentTarget.value })}>
            {#each leadOptions as title (title)}
              <option value={title}>{title}</option>
            {/each}
          </select>
        </div>
        {#if canSyncNow}<button class="ghost" onclick={syncNow}>{i18n.t("sync.now")}</button>{/if}
      </div>
      {#if settings.value.syncEnabled && !mvConnected}
        <p class="say" role="status"><span class="dot"></span><span>{i18n.t("config.sync.waitMv")}</span></p>
      {:else}
        <p class="say" class:ok={settings.value.syncEnabled && chip.tone === "ok"} class:warn={syncWarn} role="status">
          <span class="dot"></span>
          <span>{syncText}{#if lastSync && !syncWarn}<br />{lastSync}{/if}</span>
        </p>
      {/if}
    </section>
  </div>

  <section class="windows-head" aria-labelledby="windows-title">
    <div>
      <h2 id="windows-title">{i18n.t("config.overlayWindows")} <span class="count">· {i18n.t("config.shownCount", { n: shownCount, total: TILES.length })}</span></h2>
      <p class="note" class:attention={anyPlacing}>
        {#if anyPlacing}{i18n.t("config.arrangeHint")}{:else if shownCount === 0}{i18n.t("config.arrangeEmpty")}{:else}{i18n.t("config.arrangeNote")}{/if}
      </p>
    </div>
    <div class="group">
      {#if anyPlacing}
        <button class="primary" disabled={busy} onclick={() => all("lock")}>{i18n.t("config.arrangeDone")}</button>
      {:else}
        <button class="ghost" disabled={arrangeDisabled} onclick={() => all("arrange")}>{i18n.t("config.arrangeTitle")}</button>
      {/if}
      <button class="ghost" disabled={busy || bulkTargets("open", { visible, placing }, emptySlots).length === 0} onclick={() => all("open")}>{i18n.t("config.showAll")}</button>
      <button class="ghost" disabled={busy || bulkTargets("close", { visible, placing }).length === 0} onclick={() => all("close")}>{i18n.t("config.hideAll")}</button>
    </div>
  </section>

  <div class="layout">
    <div class="list-col">
    <ul class="tiles">
      {#each TILES as tile, i (tile)}
        {@const st = stateOf(tile)}
        {@const name = i18n.t(`config.window.${tile}`)}
        {@const stateText = tile === "driver" && st !== "hidden" ? i18n.t("config.shownCount", { n: driversVisible, total: DRIVER_SLOTS }) : ""}
        <li class="tile" class:selected={selected === tile} class:hidden={st === "hidden"} id="tile-{tile}" style="order: {i * 2}">
          <button class="pick" aria-pressed={selected === tile} aria-controls="details" aria-label={i18n.t("config.details", { name })} onclick={() => select(tile)}>
            <span class="tile-icon">{@render icon(TILE_ICONS[tile], 22)}</span>
            <span class="name">{name}</span>
            {@render usefulChips(tile)}
            {@render stateLine(st, stateText)}
            <span class="switch-space"></span>
            <span class="chev" aria-hidden="true"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 6l6 6l-6 6" /></svg></span>
          </button>
          <div class="tile-switch">
            {#if tile === "driver"}
              {@render toggle(driversVisible > 0, name, toggleDrivers, false, "", driverSwitchTitle)}
            {:else}
              {@render toggle(visible[tile] === true, name, () => toggleWindow(tile))}
            {/if}
          </div>
        </li>
      {/each}
    </ul>
    <p class="legend">
      {#each USEFUL_ORDER as kind (kind)}
        <span><span class="chip on" aria-hidden="true">{i18n.t(`config.useful.short.${kind}`)}</span>{i18n.t(`config.profile.${kind}`)}</span>
      {/each}
      <span><span class="chip" aria-hidden="true">{i18n.t("config.useful.short.qualifying")}</span>{i18n.t("config.useful.not")}</span>
      <span>{i18n.t("config.useful.sprint")}</span>
    </p>
    </div>

    <aside class="details" id="details" aria-labelledby="d-title" style="order: {detailsOrder}" bind:this={detailsEl}>
      {#if selected}
        {@const tile = selected}
        {@const st = stateOf(tile)}
        {@const name = i18n.t(`config.window.${tile}`)}
        {@const stateText = tile === "driver" && st !== "hidden" ? i18n.t("config.shownCount", { n: driversVisible, total: DRIVER_SLOTS }) : ""}
        <div class="open-head">
          <span class="tile-icon">{@render icon(TILE_ICONS[tile], 26)}</span>
          <div class="grow">
            <h2 id="d-title">{name}</h2>
            <p class="muted">{i18n.t(tile === "driver" ? "config.driverSettings" : `config.window.${tile}.hint`)}</p>
          </div>
        </div>
        <div class="row useful-row">
          <span class="grow">{i18n.t("config.useful.in")}</span>
          <span class="pills">
            {#each USEFUL_ORDER as kind (kind)}
              <span class="pill" class:on={USEFUL_IN[tile].includes(kind)}>{i18n.t(`config.profile.${kind}`)}</span>
            {/each}
          </span>
        </div>

        {#if tile === "driver"}
          <div class="row">
            <span id="d-show">{i18n.t("config.showWindow")}</span>
            <div class="inline">
              {@render stateLine(st, stateText)}
              {@render toggle(driversVisible > 0, "", toggleDrivers, false, "d-show", driverSwitchTitle)}
            </div>
          </div>
          {@render textMode("driver")}
          {#each settings.value.drivers as number, slot (slot)}
            {@const label = `driver${slot + 1}` as const}
            <div class="row">
              <span id="s-{label}" class="slot">{i18n.t("config.driverSlot", { n: slot + 1 })}</span>
              <div class="inline">
                {@render pickDriver(number, `s-${label}`, (n) => setDriver(slot, n), i18n.t("config.noDriver"))}
                {#if visible[label]}
                  <button class="ghost icon" class:active={placing.includes(label)} aria-label={`${i18n.t("config.move")}: ${i18n.t("config.window.driver")} ${slot + 1}`} title={i18n.t("config.move")} onclick={() => place(label)}>{@render icon(MOVE_ICON, 18)}</button>
                {/if}
                {@render toggle(visible[label] === true, `${i18n.t("config.window.driver")} ${slot + 1}`, () => toggleWindow(label), !visible[label] && !number, "", !visible[label] && !number ? i18n.t("config.driver.pickFirst") : "")}
              </div>
            </div>
          {/each}
        {:else}
          <div class="row">
            <span id="d-show">{i18n.t("config.showWindow")}</span>
            <div class="inline">
              {@render stateLine(st)}
              {@render toggle(visible[tile] === true, "", () => toggleWindow(tile), false, "d-show")}
            </div>
          </div>
          <div class="row">
            {#if visible[tile]}
              <span class="muted">{i18n.t("config.arrangeHint")}</span>
              <button class="ghost" class:active={placing.includes(tile)} onclick={() => place(tile)}>{i18n.t("config.moveThis")}</button>
            {:else}
              <span class="muted">{i18n.t("config.moveHidden")}</span>
            {/if}
          </div>
          {#if st === "covered"}<p class="warning">{i18n.t("config.notOnTop")}</p>{/if}

          {@render textMode(tile)}
          {#if tile === "racecontrol"}
            {@render stepRow("s-display", i18n.t("config.displaySeconds"), settings.value.raceControlDisplaySeconds, DISPLAY_SECONDS_MIN, DISPLAY_SECONDS_MAX, setDisplaySeconds)}
            <div class="row">
              <span id="s-lap">{i18n.t("config.showLap")}</span>
              {@render toggle(settings.value.raceControlShowLap, "", () => settings.update({ raceControlShowLap: !settings.value.raceControlShowLap }), false, "s-lap")}
            </div>
            <div class="end">
              <button class="ghost" onclick={showTestMessage}>{i18n.t("config.testMessage")}</button>
            </div>
          {:else if tile === "crash"}
            {@render stepRow("s-crash", i18n.t("config.crashSeconds"), settings.value.crashDisplaySeconds, CRASH_SECONDS_MIN, CRASH_SECONDS_MAX, setCrashSeconds)}
          {:else if tile === "radar"}
            <div class="row">
              <span id="s-circuit">{i18n.t("config.radarCircuit")}</span>
              <div class="select">
                <select
                  aria-labelledby="s-circuit"
                  value={String(settings.value.radarCircuit)}
                  onchange={(e) => {
                    const v = e.currentTarget.value;
                    settings.update({ radarCircuit: v === "auto" ? "auto" : Number(v) });
                  }}
                >
                  <option value="auto">{i18n.t("config.radarAuto")}</option>
                  {#each circuitOptions as c (c.key)}
                    <option value={String(c.key)}>{c.name}{c.kind === "estimate" ? ` (${i18n.t("radar.estimate").toLowerCase()})` : ""}</option>
                  {/each}
                </select>
              </div>
            </div>
            <div class="row">
              <span id="s-range">{i18n.t("config.radarRange")}</span>
              <div class="select">
                <select
                  aria-labelledby="s-range"
                  value={String(settings.value.radarRangeKm)}
                  onchange={(e) => settings.update({ radarRangeKm: RANGES_KM.find((r) => String(r) === e.currentTarget.value) })}
                >
                  {#each RANGES_KM as r (r)}
                    <option value={String(r)}>{r} km</option>
                  {/each}
                </select>
              </div>
            </div>
          {:else if tile === "moments"}
            {@render stepRow("s-jump", i18n.t("config.jumpSeconds"), settings.value.jumpSeconds, JUMP_SECONDS_MIN, JUMP_SECONDS_MAX, (n) => Number.isFinite(n) && settings.update({ jumpSeconds: n }), 5)}
          {:else if tile === "missed"}
            <div class="row">
              <span>{i18n.t("shortcuts.action.away")}</span>
              <button class="ghost" onclick={() => showView("shortcuts")}>{shortcutLabel(settings.value.shortcuts.away) || i18n.t("shortcuts.off")}</button>
            </div>
          {:else if tile === "quali"}
            {@render stepRow("s-quali", i18n.t("config.qualiRows"), settings.value.qualiRows, QUALI_ROWS_MIN, QUALI_ROWS_MAX, (n) => Number.isFinite(n) && settings.update({ qualiRows: n }))}
          {:else if tile === "battles"}
            <details>
              <summary>{i18n.t("config.rules")}</summary>
              {#each RULES as key (key)}
                {@const limit = BATTLE_LIMITS[key]}
                {@render stepRow(`s-${key}`, i18n.t(`rule.${key}`), settings.value.battle[key], limit.min, limit.max, (n) => setRule(key, n), limit.step)}
              {/each}
              <div class="end">
                <button class="ghost" onclick={() => settings.update({ battle: { ...DEFAULT_SETTINGS.battle } })}>{i18n.t("config.reset")}</button>
              </div>
            </details>
          {:else if tile === "longruns"}
            <details>
              <summary>{i18n.t("config.allocation")}</summary>
              <p class="muted">{i18n.t("config.allocationHint")}</p>
              {#each ["normal", "sprint"] as const as kind (kind)}
                <h4 class="sub">{i18n.t(`config.allocation.${kind}`)}</h4>
                {#each DRY as c (c)}
                  {@render stepRow(`s-alloc-${kind}-${c}`, i18n.t(`config.allocation.${c}`), settings.value.tyreAllocation[kind][c], 0, ALLOCATION_MAX, (n) => setAllocation(kind, c, n))}
                {/each}
              {/each}
              <div class="end">
                <button class="ghost" onclick={() => settings.update({ tyreAllocation: structuredClone(DEFAULT_SETTINGS.tyreAllocation) })}>{i18n.t("config.reset")}</button>
              </div>
            </details>
          {:else if tile === "pits"}
            {@render stepRow("s-pitloss", i18n.t("config.pitLoss"), settings.value.pitLoss, PIT_LOSS_MIN, PIT_LOSS_MAX, (n) => Number.isFinite(n) && settings.update({ pitLoss: n }), PIT_LOSS_STEP)}
            {@const lossRows = pitLossRows(settings.value)}
            <div class="row">
              <span id="s-pittable">
                {i18n.t("pitTable.row")}
                <small class="row-note">{i18n.t("pitTable.rowSummary", { n: lossRows.length, own: lossRows.filter((r) => r.own).length, check: lossRows.filter((r) => r.normalSource === "few" || r.normalSource === "default").length })}</small>
              </span>
              <button class="ghost" aria-describedby="s-pittable" onclick={() => showView("pitLoss")}>{i18n.t("pitTable.open")} ›</button>
            </div>
            {@render stepRow("s-scshare", i18n.t("config.scLossShare"), settings.value.scLossShare, LOSS_SHARE_MIN, LOSS_SHARE_MAX, (n) => Number.isFinite(n) && settings.update({ scLossShare: n }), LOSS_SHARE_STEP)}
            {@render stepRow("s-vscshare", i18n.t("config.vscLossShare"), settings.value.vscLossShare, LOSS_SHARE_MIN, LOSS_SHARE_MAX, (n) => Number.isFinite(n) && settings.update({ vscLossShare: n }), LOSS_SHARE_STEP)}
            <div class="row">
              <span id="s-pitdriver">{i18n.t("config.pitDriver")}</span>
              {@render pickDriver(settings.value.pitDriver, "s-pitdriver", (n) => settings.update({ pitDriver: n }), i18n.t("config.pitDriverAuto"))}
            </div>
          {/if}
        {/if}
      {/if}
    </aside>
  </div>

  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if notice}<p class="notice" role="status">✓ {notice}</p>{/if}

  <footer>
    <p class="build">
      <span>{i18n.t("config.title")}</span>
      <span>{versionLabel(buildInfo)}</span>
      {#if buildDate}<span>{i18n.t("config.build.builtAt", { date: buildDate })}</span>{/if}
      {#if buildSource}<span>{buildSource}</span>{/if}
    </p>
    <div class="footer-actions">
      <span class="updates-at-start" title={i18n.t("update.atStartupHint")}>
        {@render toggle(settings.value.checkUpdates, "", () => settings.update({ checkUpdates: !settings.value.checkUpdates }), false, "updates-at-start")}
        <span id="updates-at-start">{i18n.t("update.atStartup")}</span>
      </span>
      <button class="link" onclick={() => void updater.look(true)}>{@render icon(FOOTER_ICONS.updates, 17)}{i18n.t("update.checkNow")}</button>
      <button class="link" disabled={busy} title={i18n.t("backup.exportHint")} onclick={exportSettings}>{@render icon(FOOTER_ICONS.exportSettings, 17)}{i18n.t("backup.export")}</button>
      <button class="link" disabled={busy} title={i18n.t("backup.importHint")} onclick={importSettings}>{@render icon(FOOTER_ICONS.importSettings, 17)}{i18n.t("backup.import")}</button>
      <button class="link" onclick={() => showView("shortcuts")}>{@render icon(FOOTER_ICONS.shortcuts, 17)}{i18n.t("shortcuts.open")}</button>
      <button class="link" onclick={() => showView("about")}>{@render icon(FOOTER_ICONS.about, 17)}{i18n.t("about.open")}</button>
    </div>
  </footer>
  {/if}

  <dialog class="confirm" bind:this={confirmEl} aria-labelledby="confirm-title" oncancel={() => (pending = null)}>
    {#if pending}
      {@const s = pending.parsed.summary}
      <h2 id="confirm-title">{i18n.t("backup.confirmTitle")}</h2>
      <p>{i18n.t("backup.confirmText", { name: pending.name })}</p>
      <ul>
        {#if s.exported}<li>{i18n.t("backup.confirmExported", { date: formatDateTime(s.exported, i18n.locale) })}{#if s.version}{" · "}{s.version}{/if}</li>{/if}
        <li>{i18n.t("backup.confirmSetups", { count: String(s.setups) })}</li>
        <li>{i18n.t("backup.confirmWindows", { count: String(s.windows) })}</li>
      </ul>
      <p class="warning-text">{i18n.t("backup.confirmUndo")}</p>
      <div class="confirm-actions">
        <button class="ghost" onclick={() => (pending = null)}>{i18n.t("backup.cancel")}</button>
        <button class="ghost danger" onclick={confirmImport}>{i18n.t("backup.replace")}</button>
      </div>
    {/if}
  </dialog>
</main>

<style>
  /* Colours of this window only; the overlay windows keep their F1 TV look (theme.css). */
  :global(:root) {
    --c-bg: #141621;
    --c-card: #1e2130;
    --c-line: #3a3f53;
    --c-text: #f1f2f6;
    --c-soft: #d3d6e2;
    --c-muted: #a5aabb;
    --c-field: #161823;
    --c-accent: #3d64d8;
    --c-accent-line: #6d8ff0;
    --c-btn-line: #555b72;
    --c-off: #9095a8;
    --c-off-bg: #2a2e3e;
    --c-off-text: #8a8fa2;
    --c-sel: #28304d;
    --c-chip-bg: #263463;
    --c-chip-line: #4a5fa8;
    --c-chip-text: #d5defb;
    --c-hidden-bg: #1a1c29;
    --c-hidden-line: #4a4f66;
    --c-ok-bg: #12301f;
    --c-ok-line: #2e7d4f;
    --c-ok-text: #c8f0d6;
    --c-ok-dot: #3ccf7a;
    --c-warn-bg: #352b12;
    --c-warn-line: #8f7224;
    --c-warn-text: #f4d681;
    --c-warn-dot: #e0a93a;
    --c-focus: #8fb0ee;
    --c-error: #ff8a80;
  }
  :global(:root[data-theme="light"]) {
    --c-bg: #f2f3f7;
    --c-card: #ffffff;
    --c-line: #d3d6e0;
    --c-text: #151722;
    --c-soft: #33374a;
    --c-muted: #555b6c;
    --c-field: #ffffff;
    --c-accent: #2b4fc0;
    --c-accent-line: #2b4fc0;
    --c-btn-line: #b3b7c6;
    --c-off: #8a8fa0;
    --c-off-bg: #e6e8ee;
    --c-off-text: #737889;
    --c-sel: #e9eefc;
    --c-chip-bg: #e3e9fb;
    --c-chip-line: #b9c6ef;
    --c-chip-text: #21409f;
    --c-hidden-bg: #fafbfc;
    --c-hidden-line: #b9bdcb;
    --c-ok-bg: #e5f5ec;
    --c-ok-line: #8fcfa9;
    --c-ok-text: #14532d;
    --c-ok-dot: #1d8a4b;
    --c-warn-bg: #fbf1d9;
    --c-warn-line: #dcb253;
    --c-warn-text: #5e4200;
    --c-warn-dot: #c98516;
    --c-focus: #2b4fc0;
    --c-error: #b3261e;
  }
  :global(body) {
    margin: 0;
    font-family: "Lexend", -apple-system, BlinkMacSystemFont, "Helvetica Neue", sans-serif;
    font-size: 14px;
    line-height: 1.45;
    background: var(--c-bg);
    color: var(--c-text);
    -webkit-user-select: none;
    user-select: none;
  }
  main {
    padding: 18px 22px 18px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  h1,
  h2,
  p,
  ul {
    margin: 0;
  }
  h1,
  h2 {
    font-family: var(--font-display);
    font-weight: 700;
    letter-spacing: -0.01em;
  }
  h1 {
    flex: 1 1 auto;
    min-width: 0;
    font-size: 18px;
  }
  h2 {
    font-size: 14px;
  }
  .muted {
    font-size: 13px;
    color: var(--c-muted);
  }
  .grow {
    flex: 1;
    min-width: 0;
  }

  button {
    font: inherit;
    color: inherit;
    cursor: pointer;
  }
  button:disabled {
    cursor: default;
  }
  button:focus-visible,
  select:focus-visible,
  input:focus-visible,
  summary:focus-visible,
  .language:focus-within {
    outline: 2px solid var(--c-focus);
    outline-offset: 2px;
  }

  /* ---- Title bar: logo, name, light/dark and language ---- */
  header {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 44px;
  }
  .logo {
    display: block;
    flex: none;
    margin: -4px;
  }
  .language {
    position: relative;
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    padding: 0 8px 0 10px;
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    background: var(--c-card);
    color: var(--c-soft);
    cursor: pointer;
  }
  /* "Always on top" van dit venster zelf, als schakelaar naast uiterlijk en taal. */
  .on-top {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 6px 0 12px;
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    background: var(--c-card);
    color: var(--c-soft);
    cursor: pointer;
  }
  .on-top .switch {
    width: 40px;
    height: 24px;
    border-radius: 12px;
  }
  .on-top .switch .knob {
    width: 16px;
    height: 16px;
  }
  .on-top .switch.on .knob {
    left: 20px;
  }
  .language :global(svg) {
    display: block;
  }
  .language select {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    min-width: 0;
    opacity: 0;
    cursor: pointer;
  }

  /* ---- One status line ---- */
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: -4px;
    padding: 9px 14px;
    border: 1px solid var(--c-line);
    border-radius: 8px;
    background: var(--c-card);
    color: var(--c-soft);
  }
  p.bar.warn .bar-action {
    flex: none;
    margin-left: auto;
    color: inherit;
    text-decoration: underline;
    white-space: nowrap;
  }
  .bar b {
    font-weight: 600;
  }
  .bar.ok {
    background: var(--c-ok-bg);
    border-color: var(--c-ok-line);
    color: var(--c-ok-text);
  }
  .bar.warn {
    background: var(--c-warn-bg);
    border-color: var(--c-warn-line);
    color: var(--c-warn-text);
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c-off);
  }
  .ok > .dot {
    background: var(--c-ok-dot);
  }
  .warn > .dot {
    background: var(--c-warn-dot);
  }

  /* ---- Buttons and controls ---- */
  .segmented {
    display: flex;
    flex: none;
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    overflow: hidden;
  }
  .segmented button {
    height: 34px;
    padding: 0 12px;
    border: 0;
    background: var(--c-card);
    color: var(--c-soft);
    white-space: nowrap;
  }
  .segmented button + button {
    border-left: 1px solid var(--c-btn-line);
  }
  .segmented button[aria-pressed="true"] {
    background: var(--c-accent);
    color: #fff;
  }
  .segmented.icons button {
    width: 36px;
    padding: 0;
    display: grid;
    place-items: center;
  }
  .primary,
  .ghost {
    flex: none;
    height: 36px;
    padding: 0 14px;
    border-radius: 6px;
    white-space: nowrap;
  }
  .primary {
    background: var(--c-accent);
    border: 1px solid var(--c-accent);
    color: #fff;
    font-weight: 600;
  }
  .ghost {
    background: var(--c-card);
    border: 1px solid var(--c-btn-line);
    color: var(--c-text);
  }
  .ghost.active {
    background: var(--c-sel);
    border-color: var(--c-accent-line);
  }
  /* Grey when there is nothing to do: never a paler blue that still looks clickable. */
  .primary:disabled,
  .ghost:disabled {
    background: var(--c-off-bg);
    border-color: var(--c-off-bg);
    color: var(--c-off-text);
  }
  .ghost.icon {
    width: 36px;
    padding: 0;
    display: grid;
    place-items: center;
  }
  .ghost.danger {
    border-color: var(--c-error);
    color: var(--c-error);
  }
  .plain {
    flex: none;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--c-muted);
  }
  .plain:hover {
    background: var(--c-sel);
    color: var(--c-text);
  }
  .link {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--c-accent-line);
    font-weight: 500;
  }
  :global(:root[data-theme="light"]) .link {
    color: var(--c-accent);
  }
  .link:hover {
    text-decoration: underline;
  }
  .group {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 8px;
  }

  .switch {
    flex: none;
    position: relative;
    width: 46px;
    height: 26px;
    padding: 0;
    background: transparent;
    border: 2px solid var(--c-off);
    border-radius: 13px;
  }
  .switch .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--c-off);
  }
  .switch.on {
    background: var(--c-accent);
    border-color: var(--c-accent);
  }
  .switch.on .knob {
    left: 22px;
    background: #fff;
  }
  .switch:disabled {
    opacity: 0.4;
  }

  .stepper {
    flex: none;
    display: flex;
    align-items: center;
    height: 36px;
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    background: var(--c-card);
    overflow: hidden;
  }
  .stepper button {
    width: 34px;
    height: 34px;
    border: 0;
    background: transparent;
    font-size: 16px;
  }
  .stepper button:disabled {
    color: var(--c-off-text);
  }
  .stepper input {
    width: 44px;
    height: 34px;
    box-sizing: border-box;
    padding: 0;
    border: 0;
    border-left: 1px solid var(--c-line);
    border-right: 1px solid var(--c-line);
    background: transparent;
    color: var(--c-text);
    font: inherit;
    text-align: center;
    appearance: textfield;
    -moz-appearance: textfield;
  }
  .stepper .unit + button,
  .stepper input:has(+ .unit) {
    border-right: 0;
  }
  .stepper .unit {
    padding-right: 8px;
    margin-left: -6px;
    color: var(--c-muted);
    border-right: 1px solid var(--c-line);
    height: 34px;
    line-height: 34px;
  }
  .stepper input::-webkit-outer-spin-button,
  .stepper input::-webkit-inner-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }

  .select {
    position: relative;
    min-width: 0;
    flex: 0 1 220px;
  }
  .select::after {
    content: "";
    position: absolute;
    right: 12px;
    top: 50%;
    width: 6px;
    height: 6px;
    margin-top: -5px;
    border-right: 1.6px solid var(--c-muted);
    border-bottom: 1.6px solid var(--c-muted);
    transform: rotate(45deg);
    pointer-events: none;
  }
  select {
    appearance: none;
    height: 36px;
    width: 100%;
    min-width: 110px;
    box-sizing: border-box;
    padding: 0 30px 0 10px;
    background: var(--c-field);
    color: var(--c-text);
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    font: inherit;
    cursor: pointer;
  }
  .text {
    flex: 1 1 120px;
    min-width: 0;
    height: 36px;
    box-sizing: border-box;
    padding: 0 10px;
    background: var(--c-field);
    color: var(--c-text);
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    font: inherit;
    -webkit-user-select: text;
    user-select: text;
  }

  /* ---- Top row: setup and keeping screens in sync, equally high ---- */
  .top {
    display: grid;
    grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
    gap: 14px;
    align-items: stretch;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    background: var(--c-card);
    border: 1px solid var(--c-line);
    border-radius: 10px;
  }
  .setup-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 10px;
  }
  .setup-row.sub {
    padding-top: 10px;
    border-top: 1px solid var(--c-line);
    color: var(--c-soft);
  }
  .setup-row h2,
  .setup-row label {
    flex: none;
  }
  .setup-select {
    flex: 1 1 200px;
  }
  .session-select {
    flex: 0 1 190px;
  }
  .lead-select {
    flex: 1 1 140px;
  }
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    color: var(--c-soft);
  }
  /* A status said in words, with a coloured dot: no box. */
  .say {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 13px;
    color: var(--c-muted);
  }
  .say .dot {
    position: relative;
    top: -1px;
  }
  .say.ok {
    color: var(--c-soft);
  }
  .say.warn {
    color: var(--c-warn-text);
  }
  .sync-head {
    display: flex;
    align-items: flex-start;
    gap: 14px;
  }
  .sync-head .switch {
    margin-top: 1px;
  }
  .sync-head .muted {
    margin-top: 3px;
  }

  /* ---- Overlay windows ---- */
  .windows-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 16px;
  }
  .windows-head .group {
    flex: 0 1 auto;
  }
  .count {
    font-family: "Lexend", sans-serif;
    font-weight: 400;
    color: var(--c-muted);
  }
  .note {
    margin-top: 3px;
    font-size: 13px;
    color: var(--c-muted);
  }
  .note.attention {
    color: var(--c-warn-text);
  }

  /* Rows on the left, the settings of the chosen one on the right. */
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(320px, 400px);
    gap: 16px;
    align-items: start;
  }
  .list-col {
    grid-column: 1;
    grid-row: 1;
    min-width: 0;
  }
  .tiles {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    background: var(--c-card);
    border: 1px solid var(--c-line);
    border-radius: 10px;
    overflow: hidden;
  }
  .tile {
    position: relative;
    border-top: 1px solid var(--c-line);
  }
  .tile:first-child {
    border-top: 0;
  }
  .tile.selected {
    background: var(--c-sel);
  }
  .tile.selected::before {
    content: "";
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 3px;
    background: var(--c-accent);
    pointer-events: none;
  }
  .pick {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr) auto 118px 40px 16px;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 46px;
    box-sizing: border-box;
    padding: 6px 12px 6px 14px;
    border: 0;
    background: transparent;
    text-align: left;
  }
  .pick:hover {
    background: var(--c-sel);
  }
  .tile-icon {
    display: block;
    line-height: 0;
    color: var(--c-soft);
  }
  .tile.hidden .pick .tile-icon,
  .tile.hidden .pick .name {
    color: var(--c-muted);
  }
  .pick .name {
    font-weight: 500;
    font-size: 14px;
    line-height: 1.3;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chev {
    line-height: 0;
    color: var(--c-muted);
  }
  .tile-switch {
    position: absolute;
    top: 50%;
    right: 40px;
    transform: translateY(-50%);
  }
  /* R / Q / P: in which sessions a window is worth having open. */
  .chips {
    display: flex;
    gap: 4px;
  }
  .chip {
    display: inline-grid;
    place-items: center;
    min-width: 26px;
    height: 22px;
    padding: 0 3px;
    box-sizing: border-box;
    border: 1px dashed var(--c-line);
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--c-line);
  }
  .chip.on {
    border: 1px solid var(--c-chip-line);
    background: var(--c-chip-bg);
    color: var(--c-chip-text);
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
    margin-top: 8px;
    font-size: 12.5px;
    color: var(--c-muted);
  }
  .legend .chip {
    margin-right: 6px;
    vertical-align: middle;
  }
  .useful-row {
    cursor: default;
  }
  .pills {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
  }
  .pill {
    padding: 2px 9px;
    border: 1px dashed var(--c-line);
    border-radius: 999px;
    font-size: 12.5px;
    color: var(--c-muted);
  }
  .pill.on {
    border: 1px solid var(--c-chip-line);
    background: var(--c-chip-bg);
    color: var(--c-chip-text);
  }
  .state {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
    color: var(--c-soft);
  }
  .state.off {
    color: var(--c-muted);
  }
  .state.warn {
    color: var(--c-warn-text);
  }

  .details {
    grid-column: 2;
    grid-row: 1;
    display: flex;
    flex-direction: column;
    padding: 14px 18px;
    background: var(--c-card);
    border: 2px solid var(--c-accent-line);
    border-radius: 10px;
  }
  :global(:root[data-theme="light"]) .details {
    border-color: var(--c-accent);
  }
  .details > .row:last-child {
    border-bottom: 0;
  }
  .open-head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--c-line);
  }
  .open-head .tile-icon {
    margin-top: 1px;
  }
  .open-head h2 {
    font-size: 15px;
  }
  .open-head .muted {
    margin-top: 3px;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 52px;
    box-sizing: border-box;
    padding: 6px 0;
    border-bottom: 1px solid var(--c-line);
    color: var(--c-soft);
  }
  .row-note {
    display: block;
    font-size: 12px;
    color: var(--c-muted);
  }
  .row > span {
    min-width: 0;
  }
  .row > .slot {
    flex: none;
    white-space: nowrap;
  }
  .row.text-mode {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
    padding: 8px 0 10px;
  }
  .row-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .sub-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 10px 8px 12px;
    border-radius: 8px;
    background: var(--c-bg);
    font-size: 13px;
    color: var(--c-muted);
  }
  .inline {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .end {
    display: flex;
    justify-content: flex-end;
    padding-top: 12px;
    margin-top: auto;
  }
  .warning {
    padding: 8px 12px;
    margin: 6px 0;
    border-radius: 6px;
    font-size: 13px;
    color: var(--c-warn-text);
    background: var(--c-warn-bg);
  }
  summary {
    padding: 14px 0;
    border-bottom: 1px solid var(--c-line);
    color: var(--c-soft);
    cursor: pointer;
  }
  details > .muted {
    margin: 10px 0 0;
  }
  h4.sub {
    margin: 14px 0 0;
    color: var(--c-soft);
    font-size: 13px;
    font-weight: 600;
  }

  /* No room beside the title: "Always on top" gets its own line below it. */
  @media (max-width: 640px) {
    header {
      flex-wrap: wrap;
    }
    h1 {
      flex-basis: 0;
    }
    .on-top {
      order: 1;
      flex: 1 0 100%;
      box-sizing: border-box;
      justify-content: space-between;
    }
  }

  /* ---- Narrow window: the settings below the list, sync below that ---- */
  @media (max-width: 760px) {
    h1 {
      font-size: 15px;
    }
    .top {
      display: contents;
    }
    .setups {
      order: 2;
    }
    .windows-head {
      order: 3;
    }
    /* One column: the settings right below the chosen row. */
    .layout {
      order: 4;
      grid-template-columns: minmax(0, 1fr);
      gap: 12px;
    }
    .list-col,
    .tiles {
      display: contents;
    }
    .tile {
      background: var(--c-card);
      border: 1px solid var(--c-line);
      border-radius: 8px;
      overflow: hidden;
    }
    .tile.selected {
      background: var(--c-sel);
    }
    .legend {
      order: 1000;
      margin-top: 0;
    }
    .details {
      grid-column: 1;
      grid-row: auto;
    }
    .pick {
      grid-template-columns: 22px minmax(0, 1fr) auto 128px 40px 16px;
    }
    .sync {
      order: 5;
    }
    .error {
      order: 6;
    }
    footer {
      order: 7;
    }
  }
  @media (max-width: 480px) {
    h1 {
      font-size: 13px;
    }
    /* Too narrow for the state text: the dot and the switch still tell it. */
    .pick > .state .label {
      display: none;
    }
    .pick {
      grid-template-columns: 22px minmax(0, 1fr) auto 8px 40px 16px;
    }
    .details .row:not(.text-mode) {
      flex-wrap: wrap;
    }
  }

  .error {
    color: var(--c-error);
    font-size: 13px;
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px 16px;
    padding-top: 12px;
    border-top: 1px solid var(--c-line);
  }
  .build {
    font-size: 12px;
    color: var(--c-muted);
    font-variant-numeric: tabular-nums;
    /* Selectable, so you can copy it into a bug report. */
    -webkit-user-select: text;
    user-select: text;
    cursor: text;
  }
  .build span + span::before {
    content: " · ";
  }
  .footer-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
  }
  .notice {
    font-size: 13px;
    color: var(--c-soft);
  }
  .link:disabled {
    color: var(--c-muted);
    text-decoration: none;
  }
  .confirm {
    max-width: 460px;
    padding: 20px 22px;
    border: 1px solid var(--c-line);
    border-radius: 10px;
    background: var(--c-card);
    color: var(--c-text);
    font-size: 14px;
    line-height: 1.45;
  }
  .confirm::backdrop {
    background: rgb(0 0 0 / 0.45);
  }
  .confirm h2 {
    margin: 0 0 8px;
    font-size: 17px;
  }
  .confirm p,
  .confirm ul {
    margin: 0 0 10px;
  }
  .confirm ul {
    padding-left: 18px;
    color: var(--c-soft);
  }
  .confirm .warning-text {
    color: var(--c-warn-text);
  }
  .confirm-actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 14px;
  }
  .footer-actions .link {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .footer-actions .link :global(svg) {
    flex: none;
  }
  .updates-at-start {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--c-soft);
  }
</style>
