<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { emit, listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { MOVE_DONE_EVENT, MOVE_MODE_EVENT } from "$lib/crash";
  import { LOCALE_NAMES, SUPPORTED_LOCALES } from "$lib/i18n/core";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live } from "$lib/live.svelte";
  import { DISPLAY_SECONDS_MAX, DISPLAY_SECONDS_MIN, SECTOR_COUNT_MAX, SECTOR_COUNT_MIN } from "$lib/settings";
  import { settings } from "$lib/settings.svelte";

  const WINDOWS = ["main", "racecontrol", "sectors", "crash"] as const;
  type WindowLabel = (typeof WINDOWS)[number];

  let visible = $state<Record<string, boolean>>({});
  let error = $state("");
  let crashMove = $state(false);

  async function refresh() {
    try {
      visible = await invoke<Record<string, boolean>>("overlay_visibility");
    } catch (e) {
      error = String(e);
    }
  }

  async function toggle(label: WindowLabel) {
    error = "";
    const closing = visible[label];
    try {
      await invoke("set_overlay_visible", { label, visible: !closing });
      // The first time the crash window is opened there is no place for it yet:
      // start in position mode, so you drag it where you want it and press Esc.
      if (label === "crash" && !closing && !(await invoke<boolean>("overlay_placed", { label }))) {
        await startPlacing();
      }
      // A closed crash window can no longer be in position mode.
      if (label === "crash" && closing && crashMove) {
        crashMove = false;
        await emit(MOVE_MODE_EVENT, false);
      }
    } catch (e) {
      error = String(e);
    }
    await refresh();
  }

  /** Shows the crash window and lets you drag and resize it; Esc locks it. */
  async function startPlacing() {
    crashMove = true;
    await emit(MOVE_MODE_EVENT, true);
  }

  async function onCrashMove() {
    error = "";
    try {
      if (crashMove) {
        crashMove = false;
        await emit(MOVE_MODE_EVENT, false);
      } else {
        if (!visible.crash) await invoke("set_overlay_visible", { label: "crash", visible: true });
        await startPlacing();
      }
    } catch (e) {
      error = String(e);
    }
    await refresh();
  }

  onMount(() => {
    const stopLive = live.start();
    const stopSettings = settings.start();
    void refresh();
    let alive = true;
    let stopDone: (() => void) | undefined;
    // The crash window locks itself when you press Esc in it.
    void listen(MOVE_DONE_EVENT, () => {
      crashMove = false;
      void refresh();
    }).then((unlisten) => {
      if (alive) stopDone = unlisten;
      else unlisten();
    });
    // Overlay windows load at startup: give them the saved settings and language.
    settings.broadcast();
    return () => {
      alive = false;
      stopDone?.();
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

  function onDisplaySeconds(event: Event) {
    const value = (event.currentTarget as HTMLInputElement).valueAsNumber;
    if (Number.isFinite(value)) settings.update({ raceControlDisplaySeconds: value });
  }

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

  function onSectorCount(event: Event) {
    const value = (event.currentTarget as HTMLInputElement).valueAsNumber;
    if (Number.isFinite(value)) settings.update({ sectorCount: value });
  }
</script>

<main>
  <h1>{i18n.t("config.title")}</h1>
  <p class="status" class:ok={status.ok}><span class="dot"></span>{status.text}</p>

  <section>
    <h2>{i18n.t("config.windows")}</h2>
    <ul class="windows">
      {#each WINDOWS as label (label)}
        <li>
          <div>
            <div class="name">{i18n.t(`config.window.${label}`)}</div>
            <div class="hint">{i18n.t(`config.window.${label}.hint`)}</div>
          </div>
          <button class:on={visible[label]} onclick={() => toggle(label)}>
            {visible[label] ? i18n.t("config.close") : i18n.t("config.open")}
          </button>
        </li>
      {/each}
    </ul>
    <p class="hint">{i18n.t("config.windowsHint")}</p>
    <button class="test" onclick={showTestMessage}>{i18n.t("config.testMessage")}</button>
    <div class="field">
      <span>
        {i18n.t("config.crashMove")}
        <small class="hint">{i18n.t("config.crashMoveHint")}</small>
      </span>
      <button class:on={crashMove} onclick={onCrashMove}>
        {crashMove ? i18n.t("config.crashMoveStop") : i18n.t("config.crashMoveStart")}
      </button>
    </div>
    {#if error}<p class="error">{error}</p>{/if}
  </section>

  <section>
    <h2>{i18n.t("config.settings")}</h2>

    <label class="field">
      <span>{i18n.t("config.displaySeconds")}</span>
      <input
        type="number"
        min={DISPLAY_SECONDS_MIN}
        max={DISPLAY_SECONDS_MAX}
        step="1"
        value={settings.value.raceControlDisplaySeconds}
        onchange={onDisplaySeconds}
      />
    </label>

    <label class="field">
      <span>{i18n.t("config.showLap")}</span>
      <input
        type="checkbox"
        checked={settings.value.raceControlShowLap}
        onchange={(e) => settings.update({ raceControlShowLap: e.currentTarget.checked })}
      />
    </label>

    <label class="field">
      <span>
        {i18n.t("config.sectorCount")}
        <small class="hint">{i18n.t("config.sectorCountHint")}</small>
      </span>
      <input
        type="number"
        min={SECTOR_COUNT_MIN}
        max={SECTOR_COUNT_MAX}
        step="1"
        value={settings.value.sectorCount}
        onchange={onSectorCount}
      />
    </label>

    <label class="field">
      <span>{i18n.t("config.language")}</span>
      <select value={i18n.locale} onchange={(e) => settings.setLocale(e.currentTarget.value)}>
        {#each SUPPORTED_LOCALES as locale (locale)}
          <option value={locale}>{LOCALE_NAMES[locale]}</option>
        {/each}
      </select>
    </label>
  </section>
</main>

<style>
  :global(html) {
    color-scheme: light dark;
  }
  :global(body) {
    margin: 0;
    font-family: -apple-system, BlinkMacSystemFont, "Helvetica Neue", sans-serif;
    font-size: 14px;
    background: Canvas;
    color: CanvasText;
    -webkit-user-select: none;
    user-select: none;
  }
  main {
    padding: 22px 24px 28px;
  }
  h1 {
    margin: 0 0 6px;
    font-size: 20px;
  }
  h2 {
    margin: 26px 0 10px;
    font-size: 12px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    opacity: 0.6;
  }
  .status {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    opacity: 0.85;
  }
  .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: #d9822b;
  }
  .ok .dot {
    background: #2fb24c;
  }
  .windows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .windows li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border-radius: 10px;
    background: color-mix(in srgb, CanvasText 6%, transparent);
  }
  .name {
    font-weight: 600;
  }
  .hint {
    font-size: 12px;
    opacity: 0.65;
  }
  p.hint {
    margin: 10px 2px 0;
  }
  button.test {
    margin-top: 10px;
  }
  .error {
    color: #d33;
    font-size: 12px;
  }
  button {
    font: inherit;
    padding: 6px 14px;
    border-radius: 8px;
    border: 1px solid color-mix(in srgb, CanvasText 25%, transparent);
    background: color-mix(in srgb, CanvasText 8%, transparent);
    color: inherit;
    cursor: pointer;
    min-width: 84px;
  }
  button.on {
    background: #2b7de9;
    border-color: #2b7de9;
    color: #fff;
  }
  .field {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 8px 2px;
  }
  .field small {
    display: block;
  }
  input[type="number"] {
    width: 64px;
    font: inherit;
    padding: 4px 6px;
  }
  select {
    font: inherit;
    padding: 4px 6px;
  }
</style>
