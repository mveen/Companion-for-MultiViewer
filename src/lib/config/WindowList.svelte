<script lang="ts">
  // One row per overlay window: what it is, when it is useful, and whether it is open.
  import type { Snippet } from "svelte";
  import { TILE_ICONS } from "../configIcons";
  import { i18n } from "../i18n/i18n.svelte";
  import { DRIVER_SLOTS, SESSION_KINDS, usefulIn, WINDOW_NAMES, type WindowName } from "../windows";
  import { core } from "./core.svelte";
  import Icon from "./Icon.svelte";
  import StateLine from "./StateLine.svelte";
  import Switch from "./Switch.svelte";

  type Props = { selected: WindowName; onselect: (name: WindowName) => void; toggleDrivers: () => void; driverSwitchTitle: string; children?: Snippet };
  let { selected, onselect, toggleDrivers, driverSwitchTitle, children }: Props = $props();
</script>

{#snippet usefulChips(tile: WindowName)}
  {@const kinds = usefulIn(tile)}
  <span class="chips" title={i18n.t("config.useful.summary", { list: kinds.map((k) => i18n.t(`config.profile.${k}`)).join(", ") })}>
    {#each SESSION_KINDS as kind (kind)}
      <span class="chip" class:on={kinds.includes(kind)}>{i18n.t(`config.useful.short.${kind}`)}</span>
    {/each}
  </span>
{/snippet}

<div class="list-col">
  <ul class="tiles">
    {#each WINDOW_NAMES as tile, i (tile)}
      {@const st = core.stateOf(tile)}
      {@const name = i18n.t(`config.window.${tile}`)}
      {@const stateText = tile === "driver" && st !== "hidden" ? i18n.t("config.shownCount", { n: core.driversVisible, total: DRIVER_SLOTS }) : ""}
      <li class="tile" class:selected={selected === tile} class:hidden={st === "hidden"} id="tile-{tile}" style="order: {i * 2}">
        <button class="pick" aria-pressed={selected === tile} aria-controls="details" aria-label={i18n.t("config.details", { name })} onclick={() => onselect(tile)}>
          <span class="tile-icon"><Icon d={TILE_ICONS[tile]} size={22} /></span>
          <span class="name">{name}</span>
          {@render usefulChips(tile)}
          <StateLine state={st} text={stateText} />
          <span class="switch-space"></span>
          <span class="chev" aria-hidden="true"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 6l6 6l-6 6" /></svg></span>
        </button>
        <div class="tile-switch">
          {#if tile === "driver"}
            <Switch on={core.driversVisible > 0} label={name} title={driverSwitchTitle} onclick={toggleDrivers} />
          {:else}
            <Switch on={core.visible[tile] === true} label={name} onclick={() => core.toggle(tile)} />
          {/if}
        </div>
      </li>
    {/each}
  </ul>
  <p class="legend">
    {#each SESSION_KINDS as kind (kind)}
      <span><span class="chip on" aria-hidden="true">{i18n.t(`config.useful.short.${kind}`)}</span>{i18n.t(`config.profile.${kind}`)}</span>
    {/each}
    <span><span class="chip" aria-hidden="true">{i18n.t("config.useful.short.qualifying")}</span>{i18n.t("config.useful.not")}</span>
    <span>{i18n.t("config.useful.sprint")}</span>
  </p>
  {@render children?.()}
</div>

<style>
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
  .legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
    margin-top: 8px;
    font-size: 12.5px;
    color: var(--c-muted);
  }
  .legend :global(.chip) {
    margin-right: 6px;
    vertical-align: middle;
  }
  @media (max-width: 760px) {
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
    .pick {
      grid-template-columns: 22px minmax(0, 1fr) auto 128px 40px 16px;
    }
  }
  @media (max-width: 480px) {
    /* Too narrow for the state text: the dot and the switch still tell it. */
    .pick > :global(.state .label) {
      display: none;
    }
    .pick {
      grid-template-columns: 22px minmax(0, 1fr) auto 8px 40px 16px;
    }
  }
</style>
