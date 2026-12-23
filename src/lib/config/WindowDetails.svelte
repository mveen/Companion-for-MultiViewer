<script lang="ts">
  // The page of one window: what it is, whether it is open, and its settings.
  import { fitsFilter, type WindowFilter } from "../configView";
  import { MOVE_ICON, TILE_ICONS } from "../configIcons";
  import { i18n } from "../i18n/i18n.svelte";
  import { settings } from "../settings.svelte";
  import { usefulIn, type WindowName } from "../windows";
  import { core } from "./core.svelte";
  import DriverSelect from "./DriverSelect.svelte";
  import Icon from "./Icon.svelte";
  import Switch from "./Switch.svelte";
  import TextMode from "./TextMode.svelte";
  import WindowOptions from "./WindowOptions.svelte";
  import type { View } from "./view";

  type Props = {
    name: WindowName;
    filter: WindowFilter;
    toggleDrivers: () => void;
    driverSwitchTitle: string;
    showView: (view: View) => void;
    /** Goes to the page of the shared text size. */
    onshared: () => void;
  };
  let { name, filter, toggleDrivers, driverSwitchTitle, showView, onshared }: Props = $props();

  const state = $derived(core.stateOf(name));
  const useful = $derived(usefulIn(name).map((kind) => i18n.t(`config.profile.${kind}`)).join(", "));
  const warning = $derived.by(() => {
    if (state === "moving") return i18n.t("config.state.moving");
    if (state === "covered") return i18n.t("config.notOnTop");
    return state === "shown" && !fitsFilter(name, filter) ? i18n.t("config.useful.notNow") : "";
  });

  function setDriver(slot: number, number: string) {
    settings.update({ drivers: settings.value.drivers.map((n, i) => (i === slot ? number : n)) });
  }
</script>

<div class="details" id="details">
  <section class="panel page head" aria-labelledby="d-title">
    <span class="tile-icon"><Icon d={TILE_ICONS[name]} size={34} /></span>
    <div class="grow">
      <h2 id="d-title">{i18n.t(`config.window.${name}`)}</h2>
      <p class="intro">{i18n.t(name === "driver" ? "config.driverSettings" : `config.window.${name}.hint`)}</p>
      <p class="muted">{i18n.t("config.useful.summary", { list: useful })}</p>
      {#if warning}<p class="warning">{warning}</p>{/if}
    </div>
    <div class="inline">
      <span id="d-show">{i18n.t("config.showWindow")}</span>
      {#if name === "driver"}
        <Switch on={core.driversVisible > 0} labelledby="d-show" title={driverSwitchTitle} onclick={toggleDrivers} />
      {:else}
        <Switch on={core.visible[name] === true} labelledby="d-show" onclick={() => core.toggle(name)} />
      {/if}
    </div>
  </section>

  <section class="panel options" aria-labelledby="d-title">
    {#if name === "driver"}
      <TextMode kind={name} {onshared} />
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
        {#if core.visible[name]}
          <span class="muted">{i18n.t("config.arrangeHint")}</span>
          <button class="ghost" class:active={core.placing.includes(name)} onclick={() => core.place(name)}>{i18n.t("config.moveThis")}</button>
        {:else}
          <span class="muted">{i18n.t("config.moveHidden")}</span>
        {/if}
      </div>
      <TextMode kind={name} {onshared} />
      <WindowOptions {name} {showView} />
    {/if}
  </section>
</div>

<style>
  .details {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .head {
    flex-direction: row;
    align-items: center;
    gap: 16px;
  }
  .head .tile-icon {
    color: var(--c-link);
  }
  .head p {
    margin-top: 4px;
  }
  .options {
    gap: 0;
    padding: 4px 22px;
  }
  .options > :global(.row:last-child) {
    border-bottom: 0;
  }
  .options > :global(.end) {
    padding-bottom: 14px;
  }
  .warning {
    width: fit-content;
    padding: 3px 9px;
    border-radius: 6px;
    font-size: 13px;
    color: var(--c-warn-text);
    background: var(--c-warn-bg);
  }
  .row > .slot {
    flex: none;
    white-space: nowrap;
  }
  @media (max-width: 480px) {
    .head {
      flex-wrap: wrap;
    }
    .head .grow {
      flex-basis: 220px;
    }
    .options :global(.row:not(.text-mode)) {
      flex-wrap: wrap;
    }
  }
</style>
