<script lang="ts">
  // "Lights" in the settings window: pair with the Hue Bridge, choose the room and the
  // light it goes back to, and set the colour, brightness and length per situation.
  import { onMount } from "svelte";
  import { lights } from "./config/lights.svelte";
  import Stepper from "./config/Stepper.svelte";
  import Switch from "./config/Switch.svelte";
  import { i18n } from "./i18n/i18n.svelte";
  import {
    baseValue,
    BRIGHTNESS_MAX,
    BRIGHTNESS_MIN,
    BRIGHTNESS_STEP,
    errorKey,
    isMoment,
    lightsLine,
    readBaseValue,
    readColour,
    SECONDS_MAX,
    SECONDS_MIN,
    situationKey,
    SITUATIONS,
    type LightRule,
    type Situation,
  } from "./lights";
  import { settings } from "./settings.svelte";

  let { onback }: { onback: () => void } = $props();
  let scroller = $state<HTMLElement>();
  let address = $state("");

  const now = $derived(settings.value.lights);
  const bridge = $derived(lights.status?.bridge ?? null);
  const line = $derived(lightsLine(lights.status, now));
  const room = $derived(lights.rooms?.find((r) => r.id === now.group));
  const base = $derived(baseValue(now.base));
  /** The chosen scene was removed in the Hue app. */
  const sceneGone = $derived(now.base?.kind === "scene" && !!room && !room.scenes.some((s) => baseValue({ kind: "scene", ...s }) === base));

  function change(s: Situation, patch: Partial<LightRule>) {
    lights.update({ rules: { ...now.rules, [s]: { ...now.rules[s], ...patch } } });
  }

  /** A typed colour: refused ones go back to what it was. */
  function typed(input: HTMLInputElement, old: string, set: (colour: string) => void) {
    const colour = readColour(input.value);
    if (colour) set(colour);
    input.value = colour ?? old;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && !(e.target instanceof HTMLInputElement)) onback();
  }

  onMount(() => {
    scroller?.focus({ preventScroll: true });
    if (bridge) void lights.loadRooms();
  });
</script>

<svelte:window {onkeydown} />

{#snippet colourOf(id: string, colour: string, set: (colour: string) => void)}
  <span class="colour">
    <input type="color" value={colour} aria-labelledby={id} onchange={(e) => set(e.currentTarget.value)} />
    <input class="hex" type="text" autocomplete="off" spellcheck="false" maxlength="7" value={colour} aria-labelledby={id} onchange={(e) => typed(e.currentTarget, colour, set)} />
  </span>
{/snippet}

<div class="cfg view" bind:this={scroller} tabindex="-1">
  <div class="topbar">
    <button class="primary back" onclick={onback}>
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
      {i18n.t("about.back")}
    </button>
  </div>

  <section class="panel" aria-labelledby="lv-title">
    <div class="head">
      <Switch on={now.enabled} labelledby="lv-title" disabled={(!bridge || !now.base) && !now.enabled} onclick={() => lights.update({ enabled: !now.enabled })} />
      <div class="grow">
        <h2 id="lv-title">{i18n.t("lights.title")}</h2>
        <p class="muted">{i18n.t("lights.intro")}</p>
      </div>
    </div>
    <p class="say" class:ok={line.tone === "ok"} class:warn={line.tone === "warn"} role="status">
      <span class="dot"></span>
      <span>{i18n.t(line.key, { situation: line.situation ? i18n.t(situationKey(line.situation)) : "" })}</span>
    </p>
  </section>

  <section class="panel" aria-labelledby="lv-bridge">
    <h2 id="lv-bridge">1. {i18n.t("lights.bridge")}</h2>
    {#if bridge}
      <div class="setup-row">
        <span class="grow">{bridge.name} <span class="muted">{bridge.address}</span></span>
        <button class="ghost" disabled={lights.busy !== ""} onclick={() => lights.forget()}>{i18n.t("lights.forget")}</button>
      </div>
      <p class="muted">{i18n.t("lights.forgetHint")}</p>
    {:else if lights.busy === "pair"}
      <p class="press" role="status"><span class="button-dot"></span>{i18n.t("lights.press")}</p>
    {:else}
      <p class="muted">{i18n.t("lights.findHint")}</p>
      <div class="setup-row">
        <button class="primary" disabled={lights.busy !== ""} onclick={() => lights.find()}>{i18n.t(lights.busy === "find" ? "lights.finding" : "lights.find")}</button>
        {#each lights.found ?? [] as f (f.address)}
          <button class="ghost" disabled={lights.busy !== ""} onclick={() => lights.pair(f.address)}>{i18n.t("lights.pairWith", { address: f.address })}</button>
        {/each}
      </div>
      {#if lights.found?.length === 0}<p class="say warn" role="status"><span class="dot"></span><span>{i18n.t("lights.noneFound")}</span></p>{/if}
      <form
        class="setup-row sub"
        onsubmit={(e) => {
          e.preventDefault();
          void lights.pair(address);
        }}
      >
        <label for="lv-address">{i18n.t("lights.address")}</label>
        <input id="lv-address" class="field" type="text" autocomplete="off" placeholder="192.168.1.20" bind:value={address} />
        <button class="ghost" disabled={lights.busy !== "" || !address.trim()}>{i18n.t("lights.pair")}</button>
      </form>
    {/if}
    {#if lights.error}<p class="say warn" role="alert"><span class="dot"></span><span>{i18n.t(errorKey(lights.error))}</span></p>{/if}
  </section>

  {#if bridge}
    <section class="panel" aria-labelledby="lv-room">
      <h2 id="lv-room">2. {i18n.t("lights.room")}</h2>
      <div class="setup-row">
        <label for="lv-group">{i18n.t("lights.roomLabel")}</label>
        <div class="select">
          <select id="lv-group" value={now.group} disabled={!lights.rooms} onchange={(e) => lights.update({ group: e.currentTarget.value, base: null, enabled: false })}>
            <option value="" disabled>{i18n.t("lights.choose")}</option>
            {#if now.group && lights.rooms && !room}<option value={now.group} disabled>{i18n.t("lights.goneChoice")}</option>{/if}
            {#each [false, true] as zone (zone)}
              {@const group = lights.rooms?.filter((r) => r.zone === zone) ?? []}
              {#if group.length}
                <optgroup label={i18n.t(zone ? "lights.zones" : "lights.rooms")}>
                  {#each group as r (r.id)}<option value={r.id}>{r.name}</option>{/each}
                </optgroup>
              {/if}
            {/each}
          </select>
        </div>
        <button class="ghost" disabled={lights.busy !== ""} onclick={() => lights.loadRooms()}>{i18n.t("lights.reload")}</button>
      </div>
      <div class="setup-row">
        <label for="lv-base">{i18n.t("lights.base")}</label>
        <div class="select">
          <select id="lv-base" value={sceneGone ? "gone" : base} disabled={!room} onchange={(e) => lights.update({ base: readBaseValue(e.currentTarget.value) })}>
            <option value="" disabled>{i18n.t("lights.choose")}</option>
            {#if sceneGone}<option value="gone" disabled>{i18n.t("lights.goneChoice")}</option>{/if}
            {#if room?.scenes.length}
              <optgroup label={i18n.t("lights.scenes")}>
                {#each room.scenes as s (s.id)}<option value={baseValue({ kind: "scene", ...s })}>{s.name}</option>{/each}
              </optgroup>
            {/if}
            <optgroup label={i18n.t("lights.otherwise")}>
              <option value="colour">{i18n.t("lights.fixed")}</option>
              <option value="off">{i18n.t("lights.off")}</option>
            </optgroup>
          </select>
        </div>
        {#if now.base?.kind === "colour"}
          {@const fixed = now.base}
          {@render colourOf("lv-base-name", fixed.colour, (colour) => lights.update({ base: { ...fixed, colour } }))}
          <Stepper id="lv-base-name" value={fixed.brightness} min={BRIGHTNESS_MIN} max={BRIGHTNESS_MAX} step={BRIGHTNESS_STEP} unit="%" set={(brightness) => lights.update({ base: { ...fixed, brightness } })} />
          <span id="lv-base-name" hidden>{i18n.t("lights.fixed")}</span>
        {/if}
        <button class="ghost" disabled={!now.base || sceneGone} onclick={() => lights.try(null)}>{i18n.t("lights.tryNow")}</button>
      </div>
      <p class="muted">{i18n.t("lights.baseHint")}</p>
    </section>

    <section class="panel" aria-labelledby="lv-rules">
      <h2 id="lv-rules">3. {i18n.t("lights.rules")}</h2>
      <p class="muted">{i18n.t("lights.rulesHint")}</p>
      <div class="scroll">
        <table>
          <thead>
            <tr>
              <th scope="col" colspan="2">{i18n.t("lights.col.situation")}</th>
              <th scope="col">{i18n.t("lights.col.colour")}</th>
              <th scope="col">{i18n.t("lights.col.brightness")}</th>
              <th scope="col">{i18n.t("lights.col.length")}</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each SITUATIONS as s (s)}
              {@const rule = now.rules[s]}
              {@const id = `lv-${s}`}
              <tr class:dim={!rule.on}>
                <td class="on"><Switch on={rule.on} labelledby={id} onclick={() => change(s, { on: !rule.on })} /></td>
                <th scope="row" {id}>{i18n.t(situationKey(s))}</th>
                <td class="tint">{@render colourOf(id, rule.colour, (colour) => change(s, { colour }))}</td>
                <td class="bright"><Stepper {id} value={rule.brightness} min={BRIGHTNESS_MIN} max={BRIGHTNESS_MAX} step={BRIGHTNESS_STEP} unit="%" set={(brightness) => change(s, { brightness })} /></td>
                <td class="time">
                  <span class="length">
                    {#if !isMoment(s)}
                      <span class="select">
                        <select aria-label={`${i18n.t(situationKey(s))}: ${i18n.t("lights.col.length")}`} value={rule.hold ? "hold" : "time"} onchange={(e) => change(s, { hold: e.currentTarget.value === "hold" })}>
                          <option value="hold">{i18n.t("lights.hold")}</option>
                          <option value="time">{i18n.t("lights.time")}</option>
                        </select>
                      </span>
                    {/if}
                    {#if !rule.hold}<Stepper {id} value={rule.seconds} min={SECONDS_MIN} max={SECONDS_MAX} unit="s" set={(seconds) => change(s, { seconds })} />{/if}
                  </span>
                </td>
                <td class="end"><button class="ghost" disabled={!now.base} aria-label={`${i18n.t("lights.try")}: ${i18n.t(situationKey(s))}`} onclick={() => lights.try(s)}>{i18n.t("lights.try")}</button></td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
  {/if}
</div>

<style>
  .view {
    display: flex;
    flex-direction: column;
    gap: 12px;
    outline: none;
  }
  .topbar {
    position: sticky;
    top: 0;
    z-index: 2;
    padding: 8px 0;
    background: var(--c-bg);
    border-bottom: 1px solid var(--c-line);
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .head {
    display: flex;
    align-items: flex-start;
    gap: 14px;
  }
  .head .muted {
    margin-top: 3px;
    max-width: 90ch;
  }
  .setup-row label {
    min-width: 130px;
  }
  .setup-row .select {
    flex: 0 1 260px;
  }
  .press {
    display: flex;
    align-items: center;
    gap: 12px;
    font-weight: 600;
  }
  /* The round button in the middle of the Bridge. */
  .button-dot {
    flex: none;
    width: 26px;
    height: 26px;
    border: 3px solid var(--c-accent-line);
    border-radius: 50%;
    animation: breathe 2s ease-in-out infinite;
  }
  @keyframes breathe {
    50% {
      opacity: 0.35;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .button-dot {
      animation: none;
    }
  }
  .field,
  .hex {
    height: 36px;
    box-sizing: border-box;
    padding: 0 10px;
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    background: var(--c-field);
    color: var(--c-text);
    font: inherit;
  }
  .field {
    width: 170px;
  }
  .colour {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .hex {
    width: 88px;
    font-variant-numeric: tabular-nums;
  }
  input[type="color"] {
    flex: none;
    width: 44px;
    height: 36px;
    box-sizing: border-box;
    padding: 3px;
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    background: var(--c-field);
    cursor: pointer;
  }
  .scroll {
    overflow-x: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  thead th {
    padding: 4px 12px 8px 0;
    font-size: 12px;
    font-weight: 500;
    text-align: left;
    color: var(--c-muted);
  }
  tbody th,
  td {
    padding: 8px 12px 8px 0;
    border-top: 1px solid var(--c-line);
    text-align: left;
  }
  tbody th {
    min-width: 130px;
    font-weight: 500;
  }
  .on {
    width: 46px;
  }
  .end {
    padding-right: 0;
    text-align: right;
  }
  .length {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .length .select {
    flex: none;
    width: 190px;
  }
  td :global(.stepper) {
    width: fit-content;
  }
  td > :global(button) {
    display: block;
  }
  .end > button {
    margin-left: auto;
  }
  .dim th,
  .dim .colour,
  .dim .length {
    opacity: 0.55;
  }
  /* Narrow window: each situation on lines of its own, so nothing hides behind a scroll bar. */
  @media (max-width: 860px) {
    thead {
      display: none;
    }
    tbody tr {
      display: grid;
      grid-template-columns: 46px auto 1fr auto;
      grid-template-areas: "on name name try" "tint tint bright bright" "time time time time";
      align-items: center;
      gap: 10px 12px;
      padding: 12px 0;
      border-top: 1px solid var(--c-line);
    }
    tbody th,
    td {
      padding: 0;
      border: 0;
    }
    .on {
      grid-area: on;
    }
    tbody th {
      grid-area: name;
    }
    .tint {
      grid-area: tint;
    }
    .bright {
      grid-area: bright;
    }
    .time {
      grid-area: time;
    }
    .end {
      grid-area: try;
    }
  }
</style>
