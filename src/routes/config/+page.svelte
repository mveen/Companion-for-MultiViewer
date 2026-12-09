<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { emit, listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { buildInfo, builtAtLabel, sourceLabel, versionLabel } from "../../lib/buildInfo";
  import { bulkTargets, runBulk, type BulkAction } from "../../lib/bulk";
  import { LOCALE_NAMES, SUPPORTED_LOCALES } from "../../lib/i18n/core";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import "../../lib/theme.css";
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

  const WINDOWS = ["racecontrol", "sectors", "crash", "radar", "moments", "battles", "quali", "pits"] as const;
  type CardLabel = (typeof WINDOWS)[number];
  type WindowLabel = CardLabel | `driver${number}`;
  const RULES = Object.keys(DEFAULT_SETTINGS.battle) as (keyof BattleRules)[];

  let visible = $state<Record<string, boolean>>({});
  let placing = $state<string[]>([]);
  let onTop = $state<Record<string, boolean>>({});
  let error = $state("");
  let busy = $state(false);

  async function refresh() {
    try {
      visible = await invoke<Record<string, boolean>>("overlay_visibility");
      placing = await invoke<string[]>("placing_state");
      onTop = await invoke<Record<string, boolean>>("on_top_state");
    } catch (e) {
      error = String(e);
    }
  }

  async function toggle(label: WindowLabel) {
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

  onMount(() => {
    const stopLive = live.start();
    const stopSettings = settings.start();
    void refresh();
    let alive = true;
    let stopDone: (() => void) | undefined;
    let stopOnTop: (() => void) | undefined;
    let stopVisibility: (() => void) | undefined;
    // Cmd+W closes a window without the configuration window being involved.
    void listen("overlay-visibility", () => void refresh()).then((unlisten) => {
      if (alive) stopVisibility = unlisten;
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
    const lead = s.lead;
    if (s.state === "ready") return i18n.t("sync.ready", { n: s.followers, lead });
    return i18n.t(`sync.${s.state}`, { lead });
  });
  const lastSync = $derived(
    live.sync?.lastSync
      ? i18n.t("sync.last", { time: new Date(live.sync.lastSync).toLocaleTimeString(i18n.locale) })
      : "",
  );
  const leadOptions = $derived([...new Set([settings.value.syncLead, "F1 LIVE", ...(live.sync?.titles ?? [])])]);

  async function syncNow() {
    error = "";
    try {
      await invoke("sync_now");
    } catch (e) {
      if (String(e) !== "noLead") error = String(e);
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
</script>

<main>
  <header>
    <img class="logo" src="/app-icon.png" alt="" width="56" height="56" />
    <div>
      <h1>{i18n.t("config.title")}</h1>
      <p class="build">
        <span>{versionLabel(buildInfo)}</span>
        {#if buildDate}<span>{i18n.t("config.build.builtAt", { date: buildDate })}</span>{/if}
      </p>
      {#if buildSource}<p class="build">{buildSource}</p>{/if}
      <p class="status" class:ok={status.ok}><span class="dot"></span>{status.text}</p>
    </div>
  </header>

  <section class="arrange" aria-labelledby="arrange-title">
    <div>
      <h2 id="arrange-title">{i18n.t("config.arrangeTitle")}</h2>
      <p>{i18n.t("config.arrangeHint")}</p>
    </div>
    {#if anyPlacing}
      <button class="primary" disabled={busy} onclick={() => all("lock")}>{i18n.t("config.arrangeDone")}</button>
    {:else}
      <button class="primary" disabled={arrangeDisabled} onclick={() => all("arrange")}>{i18n.t("config.arrange")}</button>
    {/if}
  </section>
  <p class="note">{i18n.t("config.arrangeNote")}</p>

  <section class="card" aria-labelledby="sync-title">
    <div class="head">
      <div class="text">
        <h3 id="sync-title">{i18n.t("sync.title")}</h3>
        <div class="hint">{i18n.t("sync.hint")}</div>
      </div>
      <button
        class="switch"
        class:on={settings.value.syncEnabled}
        role="switch"
        aria-checked={settings.value.syncEnabled}
        aria-labelledby="sync-title"
        onclick={() => settings.update({ syncEnabled: !settings.value.syncEnabled })}
      >
        <span class="knob"></span>
      </button>
    </div>
    <div class="row plain">
      <span id="s-lead">{i18n.t("sync.lead")}</span>
      <div class="select">
        <select aria-labelledby="s-lead" value={settings.value.syncLead} onchange={(e) => settings.update({ syncLead: e.currentTarget.value })}>
          {#each leadOptions as title (title)}
            <option value={title}>{title}</option>
          {/each}
        </select>
      </div>
    </div>
    <div class="row plain">
      <span role="status" class:warn={settings.value.syncEnabled && (live.sync?.state === "noLead" || live.sync?.state === "failed")}>
        {syncText}{#if lastSync}<br />{lastSync}{/if}
      </span>
      <button class="move" disabled={!live.sync || !["ready", "paused", "failed"].includes(live.sync.state)} onclick={syncNow}>{i18n.t("sync.now")}</button>
    </div>
  </section>

  <section class="card" aria-labelledby="text-title">
    <div class="head">
      <div class="text">
        <h3 id="text-title">{i18n.t("text.title")}</h3>
        <div class="hint">{i18n.t("text.hint")}</div>
      </div>
    </div>
    {@render stepper("s-text-size", i18n.t("text.size"), settings.value.textSize, TEXT_SIZE_MIN, TEXT_SIZE_MAX, (n) => Number.isFinite(n) && settings.update({ textSize: n }), 1, true)}
  </section>

  <div class="list-head">
    <h2>{i18n.t("config.overlayWindows")}</h2>
    <div class="links">
      <button class="link" disabled={busy || bulkTargets("open", { visible, placing }, emptySlots).length === 0} onclick={() => all("open")}>
        {i18n.t("config.showAll")}
      </button>
      <button class="link" disabled={busy || bulkTargets("close", { visible, placing }).length === 0} onclick={() => all("close")}>
        {i18n.t("config.hideAll")}
      </button>
    </div>
  </div>

  {#snippet stepper(id: string, text: string, value: number, min: number, max: number, set: (n: number) => void, step: number = 1, plain: boolean = false)}
    <div class="row" class:plain>
      <span id={id}>{text}</span>
      <div class="stepper" role="group" aria-labelledby={id}>
        <button type="button" aria-label={i18n.t("config.decrease")} disabled={value <= min} onclick={() => set(value - step)}>−</button>
        <input
          type="number"
          {min}
          {max}
          {step}
          {value}
          aria-labelledby={id}
          onchange={(e) => set(e.currentTarget.valueAsNumber)}
        />
        <button type="button" aria-label={i18n.t("config.increase")} disabled={value >= max} onclick={() => set(value + step)}>+</button>
      </div>
    </div>
  {/snippet}

  {#snippet followsRow(kind: string)}
    <div class="row">
      <span id="f-{kind}">{i18n.t("text.follows")}</span>
      <button
        class="switch"
        class:on={followsWindow(settings.value.textFollowsWindow, kind)}
        role="switch"
        aria-checked={followsWindow(settings.value.textFollowsWindow, kind)}
        aria-labelledby="f-{kind}"
        onclick={() => setFollows(kind, !followsWindow(settings.value.textFollowsWindow, kind))}
      >
        <span class="knob"></span>
      </button>
    </div>
  {/snippet}

  <ul class="windows">
    {#each WINDOWS as label (label)}
      <li class="card" class:closed={!visible[label]}>
        <div class="head">
          <div class="tile">
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d={ICONS[label]} />
            </svg>
          </div>
          <div class="text">
            <h3 id="w-{label}">{i18n.t(`config.window.${label}`)}</h3>
            <div class="hint">{i18n.t(`config.window.${label}.hint`)}</div>
            {#if visible[label] && onTop[label] === false}<div class="not-on-top">{i18n.t("config.notOnTop")}</div>{/if}
          </div>
          <button class="move" class:on={placing.includes(label)} disabled={!visible[label]} onclick={() => place(label)}>
            {i18n.t("config.move")}
          </button>
          <button
            class="switch"
            class:on={visible[label]}
            role="switch"
            aria-checked={visible[label] === true}
            aria-labelledby="w-{label}"
            onclick={() => toggle(label)}
          >
            <span class="knob"></span>
          </button>
        </div>

        {@render followsRow(label)}
        {#if label === "racecontrol"}
          {@render stepper("s-display", i18n.t("config.displaySeconds"), settings.value.raceControlDisplaySeconds, DISPLAY_SECONDS_MIN, DISPLAY_SECONDS_MAX, setDisplaySeconds)}
          <div class="row">
            <span id="s-lap">{i18n.t("config.showLap")}</span>
            <button
              class="switch"
              class:on={settings.value.raceControlShowLap}
              role="switch"
              aria-checked={settings.value.raceControlShowLap}
              aria-labelledby="s-lap"
              onclick={() => settings.update({ raceControlShowLap: !settings.value.raceControlShowLap })}
            >
              <span class="knob"></span>
            </button>
          </div>
        {:else if label === "crash"}
          {@render stepper("s-crash", i18n.t("config.crashSeconds"), settings.value.crashDisplaySeconds, CRASH_SECONDS_MIN, CRASH_SECONDS_MAX, setCrashSeconds)}
        {:else if label === "radar"}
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
        {:else if label === "moments"}
          {@render stepper("s-jump", i18n.t("config.jumpSeconds"), settings.value.jumpSeconds, JUMP_SECONDS_MIN, JUMP_SECONDS_MAX, (n) => Number.isFinite(n) && settings.update({ jumpSeconds: n }), 5)}
        {:else if label === "quali"}
          {@render stepper("s-quali", i18n.t("config.qualiRows"), settings.value.qualiRows, QUALI_ROWS_MIN, QUALI_ROWS_MAX, (n) => Number.isFinite(n) && settings.update({ qualiRows: n }))}
        {:else if label === "battles"}
          <details>
            <summary>{i18n.t("config.rules")}</summary>
            {#each RULES as key (key)}
              {@const limit = BATTLE_LIMITS[key]}
              {@render stepper(`s-${key}`, i18n.t(`rule.${key}`), settings.value.battle[key], limit.min, limit.max, (n) => setRule(key, n), limit.step)}
            {/each}
            <div class="row">
              <span></span>
              <button class="move" onclick={() => settings.update({ battle: { ...DEFAULT_SETTINGS.battle } })}>{i18n.t("config.reset")}</button>
            </div>
          </details>
        {:else if label === "pits"}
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
      </li>
    {/each}

    <li class="card" class:closed={!driversShown}>
      <div class="head">
        <div class="tile">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d={ICONS.driver} />
          </svg>
        </div>
        <div class="text">
          <h3>{i18n.t("config.window.driver")}</h3>
          <div class="hint">{i18n.t("config.window.driver.hint")}</div>
        </div>
      </div>
      {@render followsRow("driver")}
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
          <button class="move" class:on={placing.includes(label)} disabled={!visible[label]} onclick={() => place(label)}>{i18n.t("config.move")}</button>
          <button
            class="switch"
            class:on={visible[label]}
            role="switch"
            aria-checked={visible[label] === true}
            aria-label="{i18n.t('config.window.driver')} {slot + 1}"
            disabled={!visible[label] && !number}
            onclick={() => toggle(label)}
          >
            <span class="knob"></span>
          </button>
        </div>
      {/each}
    </li>
  </ul>

  {#if error}<p class="error" role="alert">{error}</p>{/if}

  <footer>
    <button class="ghost" onclick={showTestMessage}>{i18n.t("config.testMessage")}</button>
    <div class="lang">
      <span id="s-lang">{i18n.t("config.language")}</span>
      <div class="select">
        <select aria-labelledby="s-lang" value={i18n.locale} onchange={(e) => settings.setLocale(e.currentTarget.value)}>
          {#each SUPPORTED_LOCALES as locale (locale)}
            <option value={locale}>{LOCALE_NAMES[locale]}</option>
          {/each}
        </select>
      </div>
    </div>
  </footer>
</main>

<style>
  :global(html) {
    color-scheme: dark;
  }
  :global(body) {
    margin: 0;
    font-family: var(--font-ui);
    font-size: 12px;
    line-height: 1.5;
    background: var(--panel);
    color: var(--text);
    -webkit-user-select: none;
    user-select: none;
  }
  main {
    --edge: #4f7fd6;
    --focus: #8fb0ee;
    padding: 22px 24px 28px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  h1,
  h2,
  h3,
  p {
    margin: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .logo {
    display: block;
    flex: none;
    margin: -6px;
  }
  h1 {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 16px;
    line-height: 1.3;
    letter-spacing: -0.01em;
  }
  .build {
    margin-top: 2px;
    font-size: 11px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
    /* Selectable, so you can copy it into a bug report. */
    -webkit-user-select: text;
    user-select: text;
    cursor: text;
  }
  .build span + span::before {
    content: " · ";
  }
  .status {
    margin-top: 4px;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    color: var(--text-muted);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #d9822b;
  }
  .ok .dot {
    background: var(--flag-green);
  }
  .ok {
    color: var(--text-soft);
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
  input:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .arrange {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 16px;
    background: var(--panel-raised);
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
  }
  .arrange h2 {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 13px;
    margin-bottom: 4px;
  }
  .arrange p {
    font-size: 11px;
    color: var(--text-soft);
  }
  .primary {
    flex: none;
    height: 44px;
    min-width: 112px;
    padding: 0 22px;
    border: 1px solid var(--edge);
    border-radius: var(--corner);
    background: var(--message-blue);
    box-shadow: inset 6px 0 0 var(--f1-red);
    color: #fff;
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .primary:disabled {
    opacity: 0.4;
  }
  .note {
    margin-top: -6px;
    font-size: 11px;
    color: var(--text-muted);
  }

  .list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: -4px;
  }
  .list-head h2 {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .links {
    display: flex;
    gap: 8px;
  }
  .link {
    height: 32px;
    padding: 0 4px;
    border: 0;
    background: transparent;
    color: var(--text-soft);
    font-size: 11px;
    font-weight: 500;
    text-decoration: underline;
  }
  .link:disabled {
    opacity: 0.4;
    text-decoration: none;
  }

  .windows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .card {
    background: var(--panel-raised);
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    overflow: hidden;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
  }
  .tile {
    flex: none;
    width: 36px;
    height: 36px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--panel);
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    color: var(--text-soft);
  }
  .closed .tile {
    color: #6e6e84;
  }
  .text {
    flex: 1 1 0;
    min-width: 0;
  }
  h3 {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 12px;
    line-height: 1.3;
    margin-bottom: 2px;
  }
  .hint {
    font-size: 11px;
    color: var(--text-muted);
  }
  .not-on-top {
    margin-top: 3px;
    font-size: 11px;
    color: #d9822b;
  }

  .move {
    flex: none;
    height: 36px;
    padding: 0 12px;
    background: transparent;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    font-size: 11px;
    font-weight: 500;
  }
  .move.on {
    background: var(--message-blue);
    border-color: var(--edge);
  }
  .move:disabled {
    color: #6e6e84;
  }

  .switch {
    flex: none;
    position: relative;
    width: 48px;
    height: 28px;
    padding: 0;
    background: var(--panel);
    border: 1px solid #4a4a62;
    border-radius: var(--corner);
  }
  .switch .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 20px;
    height: 20px;
    background: var(--text-muted);
    border-radius: 1px;
  }
  .switch.on {
    background: var(--message-blue);
    border-color: var(--edge);
  }
  .switch.on .knob {
    left: 24px;
    background: #fff;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 52px;
    box-sizing: border-box;
    padding: 6px 16px 6px 66px;
    border-top: 1px solid var(--hairline);
    font-size: 11px;
    color: var(--text-soft);
  }
  .row > span {
    min-width: 0;
  }
  .stepper {
    flex: none;
    display: flex;
    align-items: center;
    height: 36px;
    background: var(--panel);
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
  }
  .stepper button {
    width: 36px;
    height: 34px;
    border: 0;
    background: transparent;
    font-size: 16px;
  }
  .stepper button:disabled {
    opacity: 0.35;
  }
  .stepper input {
    width: 44px;
    height: 34px;
    box-sizing: border-box;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 12px;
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
    flex: 0 1 230px;
  }
  .lang .select {
    flex: none;
  }
  .select::after {
    content: "";
    position: absolute;
    right: 12px;
    top: 50%;
    width: 6px;
    height: 6px;
    margin-top: -5px;
    border-right: 1.6px solid var(--text-muted);
    border-bottom: 1.6px solid var(--text-muted);
    transform: rotate(45deg);
    pointer-events: none;
  }
  select {
    appearance: none;
    height: 36px;
    width: 100%;
    min-width: 120px;
    box-sizing: border-box;
    padding: 0 32px 0 12px;
    background: var(--panel);
    color: var(--text);
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .row select {
    background: var(--panel);
  }

  .row > .slot {
    flex: none;
    white-space: nowrap;
  }
  .row.plain {
    padding-left: 16px;
  }
  .warn {
    color: #d9822b;
  }
  section.card .head {
    justify-content: space-between;
  }
  summary {
    padding: 12px 16px 12px 66px;
    border-top: 1px solid var(--hairline);
    font-size: 11px;
    color: var(--text-soft);
    cursor: pointer;
  }
  .switch:disabled {
    opacity: 0.4;
  }

  .error {
    color: var(--f1-red);
    font-size: 11px;
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-top: 4px;
  }
  .ghost {
    height: 36px;
    padding: 0 14px;
    background: transparent;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    font-size: 11px;
    font-weight: 500;
  }
  .lang {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 11px;
    color: var(--text-muted);
  }
  .lang select {
    background: var(--panel-raised);
  }
</style>
