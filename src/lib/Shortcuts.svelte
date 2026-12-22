<script lang="ts">
  // The Shortcuts view in the configuration window: which keys do what, change
  // them by pressing the new keys, and see straight away whether each one works.
  // The app registers them (src-tauri/src/shortcuts.rs); the page sends the keys.
  import { onMount } from "svelte";
  import { settings } from "./settings.svelte";
  import { i18n } from "./i18n/i18n.svelte";
  import type { MessageKey } from "./i18n/core";
  import {
    DEFAULT_SHORTCUTS,
    LEAD_IN_MAX,
    LEAD_IN_MIN,
    SHORTCUT_ACTIONS,
    fromKeyPress,
    isUsable,
    shortcutLabel,
    usedBy,
    type Registration,
    type ShortcutAction,
  } from "./shortcuts";

  let {
    onback,
    registration,
    last,
    onrecording,
  }: {
    onback: () => void;
    /** Per action: did the app manage to register it? */
    registration: Partial<Record<ShortcutAction, Registration>>;
    /** The last action from a shortcut or the Playback menu, said in words. */
    last: { text: string; tone: "ok" | "warn" | "busy" } | null;
    /** While recording, the app lets go of all shortcuts so the keys reach this page. */
    onrecording: (on: boolean) => void;
  } = $props();

  let scroller = $state<HTMLElement>();
  /** The action whose keys are being recorded. */
  let recording = $state<ShortcutAction | null>(null);
  /** Why the keys just pressed were not taken. */
  let problem = $state("");

  onMount(() => {
    scroller?.focus();
    return () => {
      if (recording) onrecording(false);
    };
  });

  const nameOf = (action: ShortcutAction) => i18n.t(`shortcuts.action.${action}` as MessageKey);

  function startRecording(action: ShortcutAction) {
    problem = "";
    recording = action;
    onrecording(true);
  }

  function stopRecording() {
    recording = null;
    onrecording(false);
  }

  function setKeys(action: ShortcutAction, keys: string) {
    settings.update({ shortcuts: { ...settings.value.shortcuts, [action]: keys } });
  }

  function onkeydown(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.code === "Escape" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      problem = "";
      stopRecording();
      return;
    }
    const keys = fromKeyPress(e);
    // Only modifiers so far: wait for the key.
    if (!keys) return;
    if (!isUsable(keys)) {
      problem = i18n.t("shortcuts.needsModifier");
      return;
    }
    const other = usedBy(settings.value.shortcuts, keys, recording);
    if (other) {
      problem = i18n.t("shortcuts.inUse", { name: nameOf(other) });
      return;
    }
    problem = "";
    const action = recording;
    stopRecording();
    setKeys(action, keys);
  }

  function stateText(action: ShortcutAction): { text: string; tone: "ok" | "warn" | "off" } {
    const r = registration[action] ?? (settings.value.shortcuts[action] ? "ok" : "off");
    const text = i18n.t(`shortcuts.state.${r}` as MessageKey);
    return { text, tone: r === "ok" ? "ok" : r === "off" ? "off" : "warn" };
  }

  const isDefault = $derived(SHORTCUT_ACTIONS.every((a) => settings.value.shortcuts[a] === DEFAULT_SHORTCUTS[a]));

  function setLeadIn(n: number) {
    if (Number.isFinite(n)) settings.update({ skipLeadIn: n });
  }
</script>

<svelte:window {onkeydown} />

<div class="shortcuts" bind:this={scroller} tabindex="-1">
  <div class="bar">
    <button class="back" onclick={onback}>
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
      {i18n.t("about.back")}
    </button>
  </div>

  <section class="card" aria-labelledby="shortcuts-title">
    <h2 id="shortcuts-title">{i18n.t("shortcuts.title")}</h2>
    <p>{i18n.t("shortcuts.intro")}</p>
    <p class="hint">{i18n.t("shortcuts.menuHint")}</p>
    {#if last}
      <p class="say" class:ok={last.tone === "ok"} class:warn={last.tone === "warn"} role="status">
        <span class="dot"></span><span>{last.text}</span>
      </p>
    {/if}
  </section>

  <section class="card list" aria-label={i18n.t("shortcuts.title")}>
    {#each SHORTCUT_ACTIONS as action (action)}
      {@const keys = settings.value.shortcuts[action]}
      {@const st = stateText(action)}
      {@const name = nameOf(action)}
      <div class="item" class:recording={recording === action}>
        <div class="what">
          <span class="name" id="sc-{action}">{name}</span>
          <span class="hint">{i18n.t(`shortcuts.action.${action}.hint` as MessageKey)}</span>
          {#if recording === action}
            <span class="hint attention" role="status">{problem || i18n.t("shortcuts.recordingHint")}</span>
          {:else}
            <span class="say small" class:ok={st.tone === "ok"} class:warn={st.tone === "warn"}><span class="dot"></span><span>{st.text}</span></span>
          {/if}
        </div>
        <div class="keys">
          <button
            class="key"
            class:active={recording === action}
            class:off={!keys}
            aria-label={i18n.t("shortcuts.change", { name })}
            aria-describedby="sc-{action}"
            onclick={() => (recording === action ? stopRecording() : startRecording(action))}
          >
            {#if recording === action}{i18n.t("shortcuts.recording")}{:else if keys}{shortcutLabel(keys)}{:else}{i18n.t("shortcuts.off")}{/if}
          </button>
          <div class="small-actions">
            <button class="link" disabled={!keys || recording !== null} onclick={() => setKeys(action, "")}>{i18n.t("shortcuts.turnOff")}</button>
            <button class="link" disabled={keys === DEFAULT_SHORTCUTS[action] || recording !== null} onclick={() => setKeys(action, DEFAULT_SHORTCUTS[action])}>{i18n.t("shortcuts.reset")} ({shortcutLabel(DEFAULT_SHORTCUTS[action])})</button>
          </div>
        </div>
      </div>
    {/each}
    <div class="end">
      <button class="ghost" disabled={isDefault || recording !== null} onclick={() => settings.update({ shortcuts: { ...DEFAULT_SHORTCUTS } })}>{i18n.t("shortcuts.resetAll")}</button>
    </div>
  </section>

  <section class="card">
    <div class="row">
      <span class="what">
        <span class="name" id="sc-leadin">{i18n.t("shortcuts.leadIn")}</span>
        <span class="hint">{i18n.t("shortcuts.leadInHint")}</span>
      </span>
      <div class="stepper" role="group" aria-labelledby="sc-leadin">
        <button type="button" aria-label={i18n.t("config.decrease")} disabled={settings.value.skipLeadIn <= LEAD_IN_MIN} onclick={() => setLeadIn(settings.value.skipLeadIn - 5)}>−</button>
        <input type="number" min={LEAD_IN_MIN} max={LEAD_IN_MAX} step="5" value={settings.value.skipLeadIn} aria-labelledby="sc-leadin" onchange={(e) => setLeadIn(e.currentTarget.valueAsNumber)} />
        <button type="button" aria-label={i18n.t("config.increase")} disabled={settings.value.skipLeadIn >= LEAD_IN_MAX} onclick={() => setLeadIn(settings.value.skipLeadIn + 5)}>+</button>
      </div>
    </div>
  </section>
</div>

<style>
  .shortcuts {
    display: flex;
    flex-direction: column;
    gap: 14px;
    outline: none;
  }
  .bar {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    padding: 8px 0;
    background: var(--c-bg);
    border-bottom: 1px solid var(--c-line);
  }
  button {
    font: inherit;
    cursor: pointer;
  }
  button:disabled {
    cursor: default;
  }
  button:focus-visible,
  input:focus-visible {
    outline: 2px solid var(--c-focus);
    outline-offset: 2px;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 0 12px;
    background: var(--c-accent);
    color: var(--c-on-accent);
    border: 1px solid var(--c-accent-line);
    border-radius: 2px;
    font-weight: 600;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px 18px;
    background: var(--c-card);
    border: 1px solid var(--c-line);
    border-radius: 2px;
  }
  .list {
    gap: 0;
    padding-top: 6px;
    padding-bottom: 12px;
  }
  h2,
  p {
    margin: 0;
  }
  h2 {
    font-size: 14px;
  }
  p {
    max-width: 80ch;
    color: var(--c-soft);
  }
  .hint {
    font-size: 12px;
    color: var(--c-muted);
  }
  .attention {
    color: var(--c-warn-text);
  }
  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 0;
    border-bottom: 1px solid var(--c-line);
  }
  .item.recording {
    background: var(--c-sel);
    margin: 0 -18px;
    padding: 12px 18px;
  }
  .what {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .name {
    font-weight: 600;
    color: var(--c-text);
  }
  .keys {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 4px;
  }
  .key {
    min-width: 120px;
    height: 34px;
    padding: 0 12px;
    background: var(--c-field);
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    color: var(--c-text);
    font-size: 15px;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.04em;
  }
  .key.off {
    color: var(--c-off-text);
    font-size: 13px;
  }
  .key.active {
    border-color: var(--c-accent-line);
    box-shadow: 0 0 0 2px var(--c-accent);
    font-size: 13px;
  }
  .small-actions {
    display: flex;
    gap: 12px;
  }
  .link {
    padding: 0;
    background: none;
    border: none;
    color: var(--c-accent-line);
    font-size: 12px;
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  :global(:root[data-theme="light"]) .link {
    color: var(--c-accent);
  }
  .link:disabled {
    color: var(--c-off-text);
    text-decoration: none;
  }
  .say {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 13px;
    color: var(--c-muted);
  }
  .say.small {
    font-size: 12px;
  }
  .say.ok {
    color: var(--c-soft);
  }
  .say.warn {
    color: var(--c-warn-text);
  }
  .dot {
    flex: none;
    position: relative;
    top: -1px;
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
  .end {
    display: flex;
    justify-content: flex-end;
    padding-top: 12px;
  }
  .ghost {
    height: 36px;
    padding: 0 14px;
    border-radius: 6px;
    background: var(--c-card);
    border: 1px solid var(--c-btn-line);
    color: var(--c-text);
    white-space: nowrap;
  }
  .ghost:disabled {
    background: var(--c-off-bg);
    border-color: var(--c-off-bg);
    color: var(--c-off-text);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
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
    color: var(--c-text);
    font-size: 16px;
  }
  .stepper button:disabled {
    color: var(--c-off-text);
  }
  .stepper input {
    width: 48px;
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
  }
  .stepper input::-webkit-outer-spin-button,
  .stepper input::-webkit-inner-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }
  @media (max-width: 560px) {
    .item {
      flex-direction: column;
      align-items: stretch;
    }
    .keys {
      align-items: flex-start;
    }
  }
</style>
