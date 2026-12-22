<script lang="ts">
  // The settings of the chosen window.
  import { MOVE_ICON, TILE_ICONS } from "../configIcons";
  import { i18n } from "../i18n/i18n.svelte";
  import { settings } from "../settings.svelte";
  import { DRIVER_SLOTS, SESSION_KINDS, usefulIn, WINDOW_NAMES, type WindowName } from "../windows";
  import { core } from "./core.svelte";
  import DriverSelect from "./DriverSelect.svelte";
  import Icon from "./Icon.svelte";
  import StateLine from "./StateLine.svelte";
  import Switch from "./Switch.svelte";
  import TextMode from "./TextMode.svelte";
  import WindowOptions from "./WindowOptions.svelte";
  import type { View } from "./view";

  type Props = {
    tile: WindowName;
    toggleDrivers: () => void;
    driverSwitchTitle: string;
    showView: (view: View) => void;
    element?: HTMLElement;
  };
  let { tile, toggleDrivers, driverSwitchTitle, showView, element = $bindable() }: Props = $props();

  const st = $derived(core.stateOf(tile));
  const name = $derived(i18n.t(`config.window.${tile}`));
  const stateText = $derived(tile === "driver" && st !== "hidden" ? i18n.t("config.shownCount", { n: core.driversVisible, total: DRIVER_SLOTS }) : "");
  /**
   * Where the panel goes in a narrow window: right after the chosen row.
   * Rows have the even places, so this is an odd one.
   */
  const order = $derived(WINDOW_NAMES.indexOf(tile) * 2 + 1);

  function setDriver(slot: number, number: string) {
    settings.update({ drivers: settings.value.drivers.map((n, i) => (i === slot ? number : n)) });
  }
</script>

<aside class="details" id="details" aria-labelledby="d-title" style="order: {order}" bind:this={element}>
  <div class="open-head">
    <span class="tile-icon"><Icon d={TILE_ICONS[tile]} size={26} /></span>
    <div class="grow">
      <h2 id="d-title">{name}</h2>
      <p class="muted">{i18n.t(tile === "driver" ? "config.driverSettings" : `config.window.${tile}.hint`)}</p>
    </div>
  </div>
  <div class="row useful-row">
    <span class="grow">{i18n.t("config.useful.in")}</span>
    <span class="pills">
      {#each SESSION_KINDS as kind (kind)}
        <span class="pill" class:on={usefulIn(tile).includes(kind)}>{i18n.t(`config.profile.${kind}`)}</span>
      {/each}
    </span>
  </div>

  {#if tile === "driver"}
    <div class="row">
      <span id="d-show">{i18n.t("config.showWindow")}</span>
      <div class="inline">
        <StateLine state={st} text={stateText} />
        <Switch on={core.driversVisible > 0} labelledby="d-show" title={driverSwitchTitle} onclick={toggleDrivers} />
      </div>
    </div>
    <TextMode kind="driver" />
    {#each settings.value.drivers as number, slot (slot)}
      {@const label = `driver${slot + 1}` as const}
      <div class="row">
        <span id="s-{label}" class="slot">{i18n.t("config.driverSlot", { n: slot + 1 })}</span>
        <div class="inline">
          <DriverSelect value={number} labelledby={`s-${label}`} none={i18n.t("config.noDriver")} onchange={(n) => setDriver(slot, n)} />
          {#if core.visible[label]}
            <button class="ghost icon" class:active={core.placing.includes(label)} aria-label={`${i18n.t("config.move")}: ${i18n.t("config.window.driver")} ${slot + 1}`} title={i18n.t("config.move")} onclick={() => core.place(label)}><Icon d={MOVE_ICON} size={18} /></button>
          {/if}
          <Switch
            on={core.visible[label] === true}
            label={`${i18n.t("config.window.driver")} ${slot + 1}`}
            disabled={!core.visible[label] && !number}
            title={!core.visible[label] && !number ? i18n.t("config.driver.pickFirst") : ""}
            onclick={() => core.toggle(label)}
          />
        </div>
      </div>
    {/each}
  {:else}
    <div class="row">
      <span id="d-show">{i18n.t("config.showWindow")}</span>
      <div class="inline">
        <StateLine state={st} />
        <Switch on={core.visible[tile] === true} labelledby="d-show" onclick={() => core.toggle(tile)} />
      </div>
    </div>
    <div class="row">
      {#if core.visible[tile]}
        <span class="muted">{i18n.t("config.arrangeHint")}</span>
        <button class="ghost" class:active={core.placing.includes(tile)} onclick={() => core.place(tile)}>{i18n.t("config.moveThis")}</button>
      {:else}
        <span class="muted">{i18n.t("config.moveHidden")}</span>
      {/if}
    </div>
    {#if st === "covered"}<p class="warning">{i18n.t("config.notOnTop")}</p>{/if}

    <TextMode kind={tile} />
    <WindowOptions name={tile} {showView} />
  {/if}
</aside>

<style>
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
  .details > :global(.row:last-child) {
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
  .warning {
    padding: 8px 12px;
    margin: 6px 0;
    border-radius: 6px;
    font-size: 13px;
    color: var(--c-warn-text);
    background: var(--c-warn-bg);
  }
  @media (max-width: 760px) {
    .details {
      grid-column: 1;
      grid-row: auto;
    }
  }
  @media (max-width: 480px) {
    .details :global(.row:not(.text-mode)) {
      flex-wrap: wrap;
    }
  }
  .row > .slot {
    flex: none;
    white-space: nowrap;
  }
</style>
