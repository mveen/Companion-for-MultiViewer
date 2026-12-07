<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { emit, listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { bulkTargets, runBulk, type BulkAction } from "$lib/bulk";
  import { LOCALE_NAMES, SUPPORTED_LOCALES } from "$lib/i18n/core";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live } from "$lib/live.svelte";
  import { CIRCUITS } from "$lib/radar/circuits";
  import { RANGES_KM } from "$lib/radar/geo";
  import { CRASH_SECONDS_MAX, CRASH_SECONDS_MIN, DISPLAY_SECONDS_MAX, DISPLAY_SECONDS_MIN } from "$lib/settings";
  import { settings } from "$lib/settings.svelte";

  const WINDOWS = ["racecontrol", "sectors", "crash", "radar"] as const;
  type WindowLabel = (typeof WINDOWS)[number];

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

  const BULK: { action: BulkAction; text: "config.openAll" | "config.lockAll" | "config.closeAll" }[] = [
    { action: "open", text: "config.openAll" },
    { action: "lock", text: "config.lockAll" },
    { action: "close", text: "config.closeAll" },
  ];

  async function all(action: BulkAction) {
    error = "";
    busy = true;
    try {
      await refresh();
      const errors = await runBulk(action, { visible, placing }, invoke);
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

  function onDisplaySeconds(event: Event) {
    const value = (event.currentTarget as HTMLInputElement).valueAsNumber;
    if (Number.isFinite(value)) settings.update({ raceControlDisplaySeconds: value });
  }

  function onCrashSeconds(event: Event) {
    const value = (event.currentTarget as HTMLInputElement).valueAsNumber;
    if (Number.isFinite(value)) settings.update({ crashDisplaySeconds: value });
  }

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

</script>

<main>
  <h1>{i18n.t("config.title")}</h1>
  <p class="status" class:ok={status.ok}><span class="dot"></span>{status.text}</p>

  <section>
    <h2>{i18n.t("config.windows")}</h2>
    <div class="bulk">
      {#each BULK as { action, text } (action)}
        <button
          class:on={action === "lock" && placing.length > 0}
          disabled={busy || bulkTargets(action, { visible, placing }).length === 0}
          onclick={() => all(action)}
        >
          {i18n.t(text)}
        </button>
      {/each}
    </div>
    <ul class="windows">
      {#each WINDOWS as label (label)}
        <li>
          <div>
            <div class="name">{i18n.t(`config.window.${label}`)}</div>
            <div class="hint">{i18n.t(`config.window.${label}.hint`)}</div>
            {#if onTop[label] === false}<div class="not-on-top">{i18n.t("config.notOnTop")}</div>{/if}
          </div>
          <div class="buttons">
            {#if visible[label]}
              <button class:on={placing.includes(label)} onclick={() => place(label)}>
                {i18n.t("config.place")}
              </button>
            {/if}
            <button class:on={visible[label]} onclick={() => toggle(label)}>
              {visible[label] ? i18n.t("config.close") : i18n.t("config.open")}
            </button>
          </div>
        </li>
      {/each}
    </ul>
    <p class="hint">{i18n.t("config.windowsHint")}</p>
    <button class="test" onclick={showTestMessage}>{i18n.t("config.testMessage")}</button>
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
      <span>{i18n.t("config.crashSeconds")}</span>
      <input
        type="number"
        min={CRASH_SECONDS_MIN}
        max={CRASH_SECONDS_MAX}
        step="1"
        value={settings.value.crashDisplaySeconds}
        onchange={onCrashSeconds}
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
      <span>{i18n.t("config.radarCircuit")}</span>
      <select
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
    </label>

    <label class="field">
      <span>{i18n.t("config.radarRange")}</span>
      <select
        value={String(settings.value.radarRangeKm)}
        onchange={(e) => settings.update({ radarRangeKm: RANGES_KM.find((r) => String(r) === e.currentTarget.value) })}
      >
        {#each RANGES_KM as r (r)}
          <option value={String(r)}>{r} km</option>
        {/each}
      </select>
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
  .bulk {
    display: flex;
    gap: 8px;
    margin-bottom: 10px;
  }
  .bulk button {
    flex: 1;
  }
  button:disabled {
    opacity: 0.4;
    cursor: default;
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
  .buttons {
    display: flex;
    gap: 8px;
  }
  .name {
    font-weight: 600;
  }
  .hint {
    font-size: 12px;
    opacity: 0.65;
  }
  .not-on-top {
    margin-top: 3px;
    font-size: 12px;
    color: #d9822b;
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
    white-space: nowrap;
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
