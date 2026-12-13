<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { emit, listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import About from "../../lib/About.svelte";
  import { buildInfo, builtAtLabel, sourceLabel, versionLabel } from "../../lib/buildInfo";
  import { bulkTargets, runBulk, type BulkAction } from "../../lib/bulk";
  import { LOCALE_NAMES, SUPPORTED_LOCALES } from "../../lib/i18n/core";
  import { formatClock } from "../../lib/i18n/format";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import "../../lib/theme.css";
  import "@fontsource/lexend/400.css";
  import "@fontsource/lexend/500.css";
  import "@fontsource/lexend/600.css";
  import { driverSlot, findSetup, PROFILE_KINDS, autoStatus, readHandled, readSessionType, readSetups, syncChip, tileState, tileTone, type ProfileKind, type SetupSummary, type TileState } from "../../lib/configView";
  import { APPEARANCES, type Appearance } from "../../lib/settings";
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
    PIT_LOSS_STEP,
  } from "../../lib/settings";
  import type { BattleRules } from "../../lib/race";
  import { settings } from "../../lib/settings.svelte";
  import { followsWindow, TEXT_SIZE_MAX, TEXT_SIZE_MIN } from "../../lib/textSize";
  import { DRIVER_SLOTS } from "../../lib/settings";

  const WINDOWS = ["racecontrol", "sectors", "crash", "radar", "moments", "battles", "quali", "pits"] as const;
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
  let view = $state<"settings" | "about">("settings");

  function showView(next: "settings" | "about") {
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
    // "About Companion" in the app menu shows this window with the About view.
    void listen("show-about", () => showView("about")).then((unlisten) => {
      if (alive) stopAbout = unlisten;
      else unlisten();
    });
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
      clearTimeout(savedTimer);
      stopLive();
      stopSettings();
    };
  });

  const status = $derived.by(() => {
    const c = live.connection;
    if (c?.kind === "connected") return { ok: true, text: i18n.t("config.status.connected") };
    if (c?.kind === "waitingForSession") return { ok: false, text: i18n.t("status.noSession") };
    if (c?.kind === "disconnected") return { ok: false, text: i18n.t("status.waiting") };
    return { ok: false, text: i18n.t("status.connecting") };
  });

  // Typing a number or pressing − / +: the settings store keeps it within its limits.
  function setDisplaySeconds(value: number) {
    if (Number.isFinite(value)) settings.update({ raceControlDisplaySeconds: value });
  }

  function setCrashSeconds(value: number) {
    if (Number.isFinite(value)) settings.update({ crashDisplaySeconds: value });
  }

  const ICONS: Record<CardLabel | "driver", string> = {
    racecontrol: "M5 21V4M5 4h12l-2 4 2 4H5",
    sectors: "M3 5h18v14H3zM3 10h18M9 10v9",
    crash: "M12 3l10 18H2zM12 10v5M12 18v.5",
    radar: "M7 16a4 4 0 010-8 5 5 0 019.5 1A3.5 3.5 0 0116 16zM9 19l-1 2M13 19l-1 2M17 19l-1 2",
    moments: "M12 7v5l3 2M3.5 12a8.5 8.5 0 102.5-6L3 9M3 4v5h5",
    battles: "M4 8h11l-3-3M20 16H9l3 3",
    quali: "M4 6h16M4 10h16M3 14h18M4 18h16",
    pits: "M12 9v4l2.5 1.5M10 2h4M12 2v3M12 21a8 8 0 100-16 8 8 0 000 16z",
    driver: "M12 4a4 4 0 110 8 4 4 0 010-8zM4 20c1.5-4 5-5 8-5s6.5 1 8 5",
  };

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
  const TILES: Tile[] = [...WINDOWS, "driver"];
  let selected = $state<Tile>("racecontrol");
  let detailsEl = $state<HTMLElement>();

  /** In a narrow window the details sit below the tiles: bring them into view. */
  function select(tile: Tile) {
    selected = tile;
    detailsEl?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }

  const driverLabels = $derived(settings.value.drivers.map((_, i) => `driver${i + 1}`));
  const driversVisible = $derived(driverLabels.filter((l) => visible[l]).length);

  function stateOf(tile: Tile): TileState {
    if (tile !== "driver") return tileState(tile, visible, placing, onTop);
    // The driver tile sums up its windows: the state that needs the user most wins.
    const states = driverLabels.map((l) => tileState(l, visible, placing, onTop));
    return (["moving", "covered", "shown"] as const).find((st) => states.includes(st)) ?? "hidden";
  }

  const shownCount = $derived(WINDOWS.filter((l) => visible[l]).length + (driversVisible > 0 ? 1 : 0));

  const chip = $derived(syncChip(settings.value.syncEnabled, live.sync?.state));
  const syncWarn = $derived(settings.value.syncEnabled && chip.tone === "warn");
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
</script>

{#snippet toggle(on: boolean, label: string, onclick: () => void, disabled: boolean = false, labelledby: string = "")}
  <button
    class="switch"
    class:on
    role="switch"
    aria-checked={on}
    aria-label={labelledby ? undefined : label}
    aria-labelledby={labelledby || undefined}
    {disabled}
    {onclick}
  >
    <span class="knob"></span>
  </button>
{/snippet}

{#snippet stepper(id: string, text: string, value: number, min: number, max: number, set: (n: number) => void, step: number = 1)}
  <div class="row">
    <span id={id}>{text}</span>
    <div class="stepper" role="group" aria-labelledby={id}>
      <button type="button" aria-label={i18n.t("config.decrease")} disabled={value <= min} onclick={() => set(value - step)}>−</button>
      <input type="number" {min} {max} {step} {value} aria-labelledby={id} onchange={(e) => set(e.currentTarget.valueAsNumber)} />
      <button type="button" aria-label={i18n.t("config.increase")} disabled={value >= max} onclick={() => set(value + step)}>+</button>
    </div>
  </div>
{/snippet}

{#snippet textMode(kind: string)}
  {@const follows = followsWindow(settings.value.textFollowsWindow, kind)}
  <div class="row">
    <span id="t-{kind}">{i18n.t("text.title")}</span>
    <div class="segmented" role="group" aria-labelledby="t-{kind}">
      <button aria-pressed={follows} onclick={() => setFollows(kind, true)}>{i18n.t("config.textMode.follow")}</button>
      <button aria-pressed={!follows} onclick={() => setFollows(kind, false)}>{i18n.t("config.textMode.fixed", { n: settings.value.textSize })}</button>
    </div>
  </div>
{/snippet}

{#snippet stateLine(st: TileState, text: string = "")}
  <span class="state {tileTone(st)}"><span class="dot"></span>{text || i18n.t(`config.state.${st}`)}</span>
{/snippet}

<main>
  <header>
    <img class="logo" src="/app-icon.png" alt="" width="48" height="48" />
    <h1>{i18n.t("config.title")}</h1>
    <p class="chip {status.ok ? 'ok' : 'warn'}"><span class="dot"></span>{status.text}</p>
    <p class="chip {chip.tone}" title={syncWarn ? syncText : undefined}><span class="dot"></span>{i18n.t(chip.key)}</p>
    <div class="spacer"></div>
    <div class="segmented" role="group" aria-label={i18n.t("config.appearance")} title={i18n.t("config.appearance.autoHint")}>
      {#each APPEARANCES as a (a)}
        <button aria-pressed={settings.value.appearance === a} onclick={() => setAppearance(a)}>{i18n.t(`config.appearance.${a}`)}</button>
      {/each}
    </div>
  </header>

  {#if view === "about"}
  <About onback={() => showView("settings")} />
  {:else}
  <div class="layout">
    <section class="windows" aria-labelledby="windows-title">
      <div class="windows-head">
        <h2 id="windows-title">{i18n.t("config.overlayWindows")} <span class="count">· {i18n.t("config.shownCount", { n: shownCount, total: TILES.length })}</span></h2>
        <div class="actions">
          {#if anyPlacing}
            <button class="primary" disabled={busy} onclick={() => all("lock")}>{i18n.t("config.arrangeDone")}</button>
          {:else}
            <button class="primary" disabled={arrangeDisabled} onclick={() => all("arrange")}>{i18n.t("config.arrangeTitle")}</button>
          {/if}
          <button class="ghost" disabled={busy || bulkTargets("open", { visible, placing }, emptySlots).length === 0} onclick={() => all("open")}>{i18n.t("config.showAll")}</button>
          <button class="ghost" disabled={busy || bulkTargets("close", { visible, placing }).length === 0} onclick={() => all("close")}>{i18n.t("config.hideAll")}</button>
        </div>
      </div>
      <p class="note" class:attention={anyPlacing}>
        {#if anyPlacing}{i18n.t("config.arrangeHint")}{:else if shownCount === 0}{i18n.t("config.arrangeEmpty")}{:else}{i18n.t("config.arrangeNote")}{/if}
      </p>

      <div class="setups" role="group" aria-labelledby="setup-title">
        <div class="setup-row">
          <h3 id="setup-title" title={i18n.t("config.setup.hint")}>{i18n.t("config.setup")}</h3>
          <div class="select setup-select">
            <select aria-labelledby="setup-title" value={chosenSetup?.name ?? ""} onchange={(e) => { chosen = e.currentTarget.value; mode = "none"; }}>
              <option value="" disabled>{setups.length === 0 ? i18n.t("config.setup.none") : i18n.t("config.setup.pick")}</option>
              {#each setups as s (s.name)}
                <option value={s.name}>{setupLabel(s)}</option>
              {/each}
            </select>
          </div>
          <button class="primary" disabled={busy || !chosenSetup} onclick={() => openSetup(chosen)}>{i18n.t("config.setup.open")}</button>
          <button class="ghost" class:active={mode === "save" || justSaved !== ""} disabled={busy} title={shownCount === 0 ? i18n.t("config.setup.saveFirst") : undefined} onclick={startSaving}>
            {justSaved ? `✓ ${i18n.t("config.setup.saved")}` : i18n.t("config.setup.saveAs")}
          </button>
          <button class="ghost icon" disabled={busy || !chosenSetup} aria-label={i18n.t("config.setup.delete")} title={i18n.t("config.setup.delete")} onclick={() => (mode = "delete")}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" /></svg>
          </button>
          <div class="spacer"></div>
          <div class="auto" title={i18n.t("config.setup.autoHint")}>
            <span id="setup-auto">{i18n.t("config.setup.auto")}</span>
            {@render toggle(settings.value.autoProfile, "", () => settings.update({ autoProfile: !settings.value.autoProfile }), false, "setup-auto")}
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
            <button class="primary" type="submit" disabled={!saveName.trim() || shownCount === 0}>{saveReplaces ? i18n.t("config.setup.replace") : i18n.t("config.setup.save")}</button>
            <button class="ghost" type="button" onclick={() => (mode = "none")}>{i18n.t("config.setup.cancel")}</button>
          </form>
          <p class="setup-hint">{shownCount === 0 ? i18n.t("config.setup.saveFirst") : i18n.t("config.setup.saveHint")}</p>
        {:else if mode === "delete" && chosenSetup}
          <div class="setup-row sub">
            <span>{i18n.t("config.setup.deleteAsk", { name: chosenSetup.name })}</span>
            <button class="ghost danger" onclick={deleteSetup}>{i18n.t("config.setup.delete")}</button>
            <button class="ghost" onclick={() => (mode = "none")}>{i18n.t("config.setup.cancel")}</button>
          </div>
        {:else if chosenSetup}
          <p class="setup-hint">{chosenSetup.windows.map(windowName).join(", ")}</p>
        {/if}
        {#if auto.state !== "off"}
          {@const session = "kind" in auto ? i18n.t(`config.profile.${auto.kind}`) : ""}
          <p class="auto-note" class:warn={auto.state === "unmarked" || auto.state === "otherScreens"} class:idle={auto.state === "waiting"} role="status">
            {#if auto.state === "waiting"}{i18n.t("config.setup.autoWaiting")}
            {:else if auto.state === "open" || auto.state === "opened"}{i18n.t("config.setup.autoOpened", { session, name: auto.name })}
            {:else if auto.state === "unmarked"}{i18n.t("config.setup.autoUnmarked", { session })}
            {:else}{i18n.t("config.setup.autoOtherScreens", { session })}{/if}
          </p>
        {/if}
      </div>

      <ul class="tiles">
        {#each TILES as tile (tile)}
          {@const st = stateOf(tile)}
          <li class="tile" class:selected={selected === tile} class:hidden={st === "hidden"}>
            <button class="pick" aria-pressed={selected === tile} aria-label={i18n.t("config.details", { name: i18n.t(`config.window.${tile}`) })} onclick={() => select(tile)}>
              <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d={ICONS[tile]} />
              </svg>
              <span class="name">{i18n.t(`config.window.${tile}`)}</span>
              {#if tile === "driver" && st !== "hidden"}
                {@render stateLine(st, i18n.t("config.shownCount", { n: driversVisible, total: DRIVER_SLOTS }))}
              {:else}
                {@render stateLine(st)}
              {/if}
            </button>
            {#if tile !== "driver"}
              <div class="tile-switch">{@render toggle(visible[tile] === true, i18n.t(`config.window.${tile}`), () => toggleWindow(tile))}</div>
            {/if}
          </li>
        {/each}
      </ul>
    </section>

    <aside class="details" aria-labelledby="d-title" bind:this={detailsEl}>
      <div class="details-head">
        <h2 id="d-title">{i18n.t(`config.window.${selected}`)}</h2>
        <p class="hint">{i18n.t(selected === "driver" ? "config.driverSettings" : `config.window.${selected}.hint`)}</p>
      </div>

      {#if selected === "driver"}
        {@render textMode("driver")}
        {#each settings.value.drivers as number, slot (slot)}
          {@const label = `driver${slot + 1}` as const}
          <div class="row">
            <span id="s-{label}" class="slot">{i18n.t("config.driverSlot", { n: slot + 1 })}</span>
            <div class="select">
              <select aria-labelledby="s-{label}" value={number} onchange={(e) => setDriver(slot, e.currentTarget.value)}>
                <option value="">{i18n.t("config.noDriver")}</option>
                {#if number && !cars.some((c) => c.number === number)}
                  <option value={number}>#{number}</option>
                {/if}
                {#each cars as c (c.number)}
                  <option value={c.number}>#{c.number} {c.name || c.tla}</option>
                {/each}
              </select>
            </div>
            {#if visible[label]}
              <button class="ghost" class:active={placing.includes(label)} onclick={() => place(label)}>{i18n.t("config.move")}</button>
            {/if}
            {@render toggle(visible[label] === true, `${i18n.t("config.window.driver")} ${slot + 1}`, () => toggleWindow(label), !visible[label] && !number)}
          </div>
        {/each}
      {:else}
        {@const st = stateOf(selected)}
        <div class="row">
          <span id="d-show">{i18n.t("config.showWindow")}</span>
          <div class="inline">
            {@render stateLine(st)}
            {@render toggle(visible[selected] === true, "", () => toggleWindow(selected as CardLabel), false, "d-show")}
          </div>
        </div>
        <div class="row">
          {#if visible[selected]}
            <span class="hint">{i18n.t("config.arrangeHint")}</span>
            <button class="ghost" class:active={placing.includes(selected)} onclick={() => place(selected as CardLabel)}>{i18n.t("config.moveThis")}</button>
          {:else}
            <span class="hint">{i18n.t("config.moveHidden")}</span>
          {/if}
        </div>
        {#if st === "covered"}<p class="warning">{i18n.t("config.notOnTop")}</p>{/if}

        {@render textMode(selected)}
        {#if selected === "racecontrol"}
          {@render stepper("s-display", i18n.t("config.displaySeconds"), settings.value.raceControlDisplaySeconds, DISPLAY_SECONDS_MIN, DISPLAY_SECONDS_MAX, setDisplaySeconds)}
          <div class="row">
            <span id="s-lap">{i18n.t("config.showLap")}</span>
            {@render toggle(settings.value.raceControlShowLap, "", () => settings.update({ raceControlShowLap: !settings.value.raceControlShowLap }), false, "s-lap")}
          </div>
          <div class="row">
            <span></span>
            <button class="ghost" onclick={showTestMessage}>{i18n.t("config.testMessage")}</button>
          </div>
        {:else if selected === "crash"}
          {@render stepper("s-crash", i18n.t("config.crashSeconds"), settings.value.crashDisplaySeconds, CRASH_SECONDS_MIN, CRASH_SECONDS_MAX, setCrashSeconds)}
        {:else if selected === "radar"}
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
        {:else if selected === "moments"}
          {@render stepper("s-jump", i18n.t("config.jumpSeconds"), settings.value.jumpSeconds, JUMP_SECONDS_MIN, JUMP_SECONDS_MAX, (n) => Number.isFinite(n) && settings.update({ jumpSeconds: n }), 5)}
        {:else if selected === "quali"}
          {@render stepper("s-quali", i18n.t("config.qualiRows"), settings.value.qualiRows, QUALI_ROWS_MIN, QUALI_ROWS_MAX, (n) => Number.isFinite(n) && settings.update({ qualiRows: n }))}
        {:else if selected === "battles"}
          <details>
            <summary>{i18n.t("config.rules")}</summary>
            {#each RULES as key (key)}
              {@const limit = BATTLE_LIMITS[key]}
              {@render stepper(`s-${key}`, i18n.t(`rule.${key}`), settings.value.battle[key], limit.min, limit.max, (n) => setRule(key, n), limit.step)}
            {/each}
            <div class="row">
              <span></span>
              <button class="ghost" onclick={() => settings.update({ battle: { ...DEFAULT_SETTINGS.battle } })}>{i18n.t("config.reset")}</button>
            </div>
          </details>
        {:else if selected === "pits"}
          {@render stepper("s-pitloss", i18n.t("config.pitLoss"), settings.value.pitLoss, PIT_LOSS_MIN, PIT_LOSS_MAX, (n) => Number.isFinite(n) && settings.update({ pitLoss: n }), PIT_LOSS_STEP)}
          <div class="row">
            <span id="s-pitdriver">{i18n.t("config.pitDriver")}</span>
            <div class="select">
              <select aria-labelledby="s-pitdriver" value={settings.value.pitDriver} onchange={(e) => settings.update({ pitDriver: e.currentTarget.value })}>
                <option value="">{i18n.t("config.pitDriverAuto")}</option>
                {#if settings.value.pitDriver && !cars.some((c) => c.number === settings.value.pitDriver)}
                  <option value={settings.value.pitDriver}>#{settings.value.pitDriver}</option>
                {/if}
                {#each cars as c (c.number)}
                  <option value={c.number}>#{c.number} {c.name || c.tla}</option>
                {/each}
              </select>
            </div>
          </div>
        {/if}
      {/if}
    </aside>
  </div>

  {#if error}<p class="error" role="alert">{error}</p>{/if}

  <footer>
    <section class="box sync" aria-labelledby="sync-title">
      <div class="box-head">
        {@render toggle(settings.value.syncEnabled, "", () => settings.update({ syncEnabled: !settings.value.syncEnabled }), false, "sync-title")}
        <div class="grow">
          <h3 id="sync-title">{i18n.t("sync.title")}</h3>
          <p class="hint">{i18n.t("sync.hint")}</p>
        </div>
      </div>
      <div class="sync-row">
        <label for="s-lead">{i18n.t("sync.lead")}</label>
        <div class="select">
          <select id="s-lead" value={settings.value.syncLead} onchange={(e) => settings.update({ syncLead: e.currentTarget.value })}>
            {#each leadOptions as title (title)}
              <option value={title}>{title}</option>
            {/each}
          </select>
        </div>
        {#if canSyncNow}<button class="ghost" onclick={syncNow}>{i18n.t("sync.now")}</button>{/if}
      </div>
      <p role="status" class="sync-status" class:warn={syncWarn}>{syncText}{#if lastSync && !syncWarn}<br />{lastSync}{/if}</p>
    </section>

    <section class="box" aria-labelledby="text-title">
      <h3 id="text-title">{i18n.t("text.size")}</h3>
      <p class="hint">{i18n.t("config.fixedHint")}</p>
      <div class="stepper" role="group" aria-labelledby="text-title">
        <button type="button" aria-label={i18n.t("config.decrease")} disabled={settings.value.textSize <= TEXT_SIZE_MIN} onclick={() => settings.update({ textSize: settings.value.textSize - 1 })}>−</button>
        <input type="number" min={TEXT_SIZE_MIN} max={TEXT_SIZE_MAX} value={settings.value.textSize} aria-labelledby="text-title" onchange={(e) => Number.isFinite(e.currentTarget.valueAsNumber) && settings.update({ textSize: e.currentTarget.valueAsNumber })} />
        <button type="button" aria-label={i18n.t("config.increase")} disabled={settings.value.textSize >= TEXT_SIZE_MAX} onclick={() => settings.update({ textSize: settings.value.textSize + 1 })}>+</button>
      </div>
    </section>

    <section class="box" aria-labelledby="lang-title">
      <h3 id="lang-title">{i18n.t("config.language")}</h3>
      <div class="select">
        <select aria-labelledby="lang-title" value={i18n.locale} onchange={(e) => settings.setLocale(e.currentTarget.value)}>
          {#each SUPPORTED_LOCALES as locale (locale)}
            <option value={locale}>{LOCALE_NAMES[locale]}</option>
          {/each}
        </select>
      </div>
      <p class="build">
        <span>{versionLabel(buildInfo)}</span>
        {#if buildDate}<span>{i18n.t("config.build.builtAt", { date: buildDate })}</span>{/if}
      </p>
      {#if buildSource}<p class="build">{buildSource}</p>{/if}
      <button class="ghost" onclick={() => showView("about")}>{i18n.t("about.open")}</button>
    </section>
  </footer>
  {/if}
</main>

<style>
  /* Colours of this window only; the overlay windows keep their F1 TV look (theme.css). */
  :global(:root) {
    --c-bg: #121320;
    --c-card: #262839;
    --c-line: #3d3f58;
    --c-text: #ffffff;
    --c-soft: #c4c8dc;
    --c-muted: #a3a7bf;
    --c-field: #121320;
    --c-accent: #2f6fe0;
    --c-accent-line: #6d9bf0;
    --c-btn-line: #6b6f8c;
    --c-off: #9195b0;
    --c-sel: #2a3352;
    --c-hidden-bg: #1a1b29;
    --c-hidden-line: #4a4d68;
    --c-ok-bg: #12301f;
    --c-ok-line: #2e7d4f;
    --c-ok-text: #c8f0d6;
    --c-ok-dot: #3ccf7a;
    --c-warn-bg: #33290f;
    --c-warn-line: #a7802a;
    --c-warn-text: #fbe7b0;
    --c-warn-dot: #f0c44a;
    --c-focus: #8fb0ee;
    --c-error: #ff8a80;
  }
  :global(:root[data-theme="light"]) {
    --c-bg: #eef0f5;
    --c-card: #ffffff;
    --c-line: #d5d7e2;
    --c-text: #1b1c27;
    --c-soft: #3f4257;
    --c-muted: #5b5d70;
    --c-field: #ffffff;
    --c-accent: #1f56b8;
    --c-accent-line: #1f56b8;
    --c-btn-line: #9a9db0;
    --c-off: #7d8096;
    --c-sel: #e8eefb;
    --c-hidden-bg: #f7f8fb;
    --c-hidden-line: #b7b9c8;
    --c-ok-bg: #e5f5ec;
    --c-ok-line: #8fcfa9;
    --c-ok-text: #14532d;
    --c-ok-dot: #1d8a4b;
    --c-warn-bg: #fdf3dc;
    --c-warn-line: #e0b45a;
    --c-warn-text: #6b4a00;
    --c-warn-dot: #d98a00;
    --c-focus: #1f56b8;
    --c-error: #b3261e;
  }
  :global(body) {
    margin: 0;
    font-family: "Lexend", -apple-system, BlinkMacSystemFont, "Helvetica Neue", sans-serif;
    font-size: 13px;
    line-height: 1.45;
    background: var(--c-bg);
    color: var(--c-text);
    -webkit-user-select: none;
    user-select: none;
  }
  main {
    padding: 18px 24px 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  h1,
  h2,
  h3,
  p,
  ul {
    margin: 0;
  }
  h1,
  h2,
  h3 {
    font-family: var(--font-display);
    font-weight: 700;
    letter-spacing: -0.01em;
  }
  h1 {
    font-size: 15px;
    margin-right: 4px;
  }
  h2 {
    font-size: 13px;
  }
  h3 {
    font-size: 12px;
  }
  .hint {
    font-size: 12px;
    color: var(--c-muted);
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
  summary:focus-visible {
    outline: 2px solid var(--c-focus);
    outline-offset: 2px;
  }

  header {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px 12px;
  }
  .logo {
    display: block;
    flex: none;
    margin: -4px;
  }
  .spacer {
    flex: 1;
  }
  .chip {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 11px;
    border: 1px solid var(--c-line);
    border-radius: 2px;
    font-size: 12px;
    color: var(--c-soft);
  }
  .chip.ok {
    background: var(--c-ok-bg);
    border-color: var(--c-ok-line);
    color: var(--c-ok-text);
  }
  .chip.warn {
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

  .segmented {
    display: flex;
    border: 1px solid var(--c-btn-line);
    border-radius: 2px;
    overflow: hidden;
    flex: none;
  }
  .segmented button {
    height: 32px;
    padding: 0 12px;
    border: 0;
    background: transparent;
    color: var(--c-soft);
  }
  .segmented button + button {
    border-left: 1px solid var(--c-btn-line);
  }
  .segmented button[aria-pressed="true"] {
    background: var(--c-accent);
    color: #fff;
  }

  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(300px, 400px);
    gap: 20px;
    align-items: start;
  }
  @media (max-width: 860px) {
    .layout {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .windows-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px 12px;
  }
  .count {
    font-family: "Lexend", sans-serif;
    font-weight: 400;
    color: var(--c-muted);
  }
  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .note {
    margin: 6px 0 10px;
    font-size: 12px;
    color: var(--c-muted);
  }
  .note.attention {
    color: var(--c-warn-text);
  }

  .primary,
  .ghost {
    flex: none;
    height: 34px;
    padding: 0 14px;
    border-radius: 2px;
    white-space: nowrap;
  }
  .primary {
    padding-left: 18px;
    background: var(--c-accent);
    border: 1px solid var(--c-accent-line);
    box-shadow: inset 5px 0 0 var(--f1-red);
    color: #fff;
    font-weight: 600;
  }
  .ghost {
    background: transparent;
    border: 1px solid var(--c-btn-line);
    color: var(--c-text);
  }
  .ghost.active {
    background: var(--c-sel);
    border-color: var(--c-accent-line);
  }
  .primary:disabled,
  .ghost:disabled {
    opacity: 0.45;
  }

  .setups {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 14px;
    padding: 10px 12px;
    background: var(--c-card);
    border: 1px solid var(--c-line);
    border-radius: 2px;
  }
  .setup-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 10px;
  }
  .setup-row.sub {
    padding-top: 8px;
    border-top: 1px solid var(--c-line);
    color: var(--c-soft);
  }
  .setup-row h3 {
    flex: none;
  }
  .setup-row .setup-select {
    flex: 1 1 240px;
    max-width: 380px;
  }
  .setup-row .session-select {
    flex: 0 1 170px;
  }
  .setup-row button {
    flex: none;
  }
  .text {
    flex: 1 1 120px;
    min-width: 0;
    height: 34px;
    box-sizing: border-box;
    padding: 0 10px;
    background: var(--c-field);
    color: var(--c-text);
    border: 1px solid var(--c-btn-line);
    border-radius: 2px;
    font: inherit;
    -webkit-user-select: text;
    user-select: text;
  }
  .text:focus-visible {
    outline: 2px solid var(--c-focus);
    outline-offset: 2px;
  }
  .ghost.icon {
    width: 34px;
    padding: 0;
    display: grid;
    place-items: center;
  }
  .ghost.danger {
    border-color: var(--c-error);
    color: var(--c-error);
  }
  .auto {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--c-soft);
    font-size: 12px;
  }
  .setup-hint {
    font-size: 12px;
    color: var(--c-muted);
  }
  .auto-note {
    padding: 6px 10px;
    font-size: 12px;
    background: var(--c-ok-bg);
    border: 1px solid var(--c-ok-line);
    border-radius: 2px;
    color: var(--c-ok-text);
  }
  .auto-note.idle {
    background: transparent;
    border-color: var(--c-line);
    color: var(--c-muted);
  }
  .auto-note.warn {
    background: var(--c-warn-bg);
    border-color: var(--c-warn-line);
    color: var(--c-warn-text);
  }
  .tiles {
    list-style: none;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
    gap: 10px;
  }
  .tile {
    position: relative;
    background: var(--c-card);
    border: 1px solid var(--c-line);
    border-radius: 2px;
  }
  .tile.hidden {
    background: var(--c-hidden-bg);
    border-style: dashed;
    border-color: var(--c-hidden-line);
  }
  .tile.selected {
    background: var(--c-sel);
    border: 2px solid var(--c-accent-line);
    margin: -1px;
  }
  .pick {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    width: 100%;
    min-height: 104px;
    box-sizing: border-box;
    padding: 14px;
    border: 0;
    background: transparent;
    text-align: left;
  }
  .tile.hidden .pick svg {
    color: var(--c-muted);
  }
  .pick .name {
    margin-top: 8px;
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 12px;
    line-height: 1.3;
  }
  .tile-switch {
    position: absolute;
    top: 12px;
    right: 12px;
  }
  .state {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--c-soft);
  }
  .state.off {
    color: var(--c-muted);
  }
  .state.warn {
    color: var(--c-warn-text);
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
    border-color: var(--c-accent-line);
  }
  .switch.on .knob {
    left: 22px;
    background: #fff;
  }
  .switch:disabled {
    opacity: 0.4;
  }

  .details {
    background: var(--c-card);
    border: 2px solid var(--c-accent-line);
    border-radius: 2px;
  }
  .details-head {
    padding: 14px 16px;
    border-bottom: 1px solid var(--c-line);
  }
  .details-head h2 {
    font-size: 14px;
    margin-bottom: 4px;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 50px;
    box-sizing: border-box;
    padding: 6px 16px;
    border-top: 1px solid var(--c-line);
    color: var(--c-soft);
  }
  .details-head + .row {
    border-top: 0;
  }
  .row > span {
    min-width: 0;
  }
  .row > .slot {
    flex: none;
    white-space: nowrap;
  }
  .inline {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .warning {
    padding: 8px 16px 10px;
    font-size: 12px;
    color: var(--c-warn-text);
    background: var(--c-warn-bg);
  }
  summary {
    padding: 14px 16px;
    border-top: 1px solid var(--c-line);
    color: var(--c-soft);
    cursor: pointer;
  }

  .stepper {
    flex: none;
    display: flex;
    align-items: center;
    height: 34px;
    border: 1px solid var(--c-btn-line);
    border-radius: 2px;
  }
  .stepper button {
    width: 34px;
    height: 32px;
    border: 0;
    background: transparent;
    font-size: 16px;
  }
  .stepper button:disabled {
    opacity: 0.35;
  }
  .stepper input {
    width: 48px;
    height: 32px;
    box-sizing: border-box;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--c-text);
    font: inherit;
    text-align: center;
    appearance: textfield;
    -moz-appearance: textfield;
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
    height: 34px;
    width: 100%;
    min-width: 110px;
    box-sizing: border-box;
    padding: 0 30px 0 10px;
    background: var(--c-field);
    color: var(--c-text);
    border: 1px solid var(--c-btn-line);
    border-radius: 2px;
    font: inherit;
    cursor: pointer;
  }

  footer {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr) minmax(0, 1fr);
    gap: 12px;
  }
  @media (max-width: 860px) {
    footer {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .box {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    padding: 12px 14px;
    background: var(--c-card);
    border: 1px solid var(--c-line);
    border-radius: 2px;
  }
  .box .select {
    width: 100%;
    flex: none;
  }
  .box-head {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .sync-row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    color: var(--c-soft);
  }
  .sync-row label {
    flex: none;
  }
  .sync-row .select {
    flex: 1 1 auto;
    width: auto;
  }
  .sync-status {
    font-size: 12px;
    color: var(--c-soft);
  }
  .sync-status.warn {
    width: 100%;
    box-sizing: border-box;
    padding: 8px 10px;
    background: var(--c-warn-bg);
    border: 1px solid var(--c-warn-line);
    border-radius: 2px;
    color: var(--c-warn-text);
  }
  .build {
    font-size: 11px;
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
  .error {
    color: var(--c-error);
    font-size: 12px;
  }
</style>
