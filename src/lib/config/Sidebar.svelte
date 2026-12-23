<script lang="ts">
  // Everything you can set, on the left: the general pages, then the windows per group.
  import { fitsFilter, syncChip, windowGroups, type WindowFilter } from "../configView";
  import { PAGE_ICONS, TILE_ICONS } from "../configIcons";
  import { i18n } from "../i18n/i18n.svelte";
  import { lightsLine, lightsShort } from "../lights";
  import { live } from "../live.svelte";
  import { settings } from "../settings.svelte";
  import { SESSION_KINDS, WINDOW_NAMES, type WindowName } from "../windows";
  import { core } from "./core.svelte";
  import Icon from "./Icon.svelte";
  import { lights } from "./lights.svelte";
  import { phone } from "./phone.svelte";
  import { setups } from "./setups.svelte";
  import Switch from "./Switch.svelte";
  import { GENERAL_PAGES, type GeneralPage, type SettingsPage } from "./view";

  type Props = {
    page: SettingsPage;
    onselect: (page: SettingsPage) => void;
    filter: WindowFilter;
    onfilter: (filter: WindowFilter) => void;
    toggleDrivers: () => void;
    driverSwitchTitle: string;
  };
  let { page, onselect, filter, onfilter, toggleDrivers, driverSwitchTitle }: Props = $props();

  const FILTERS: readonly WindowFilter[] = ["all", ...SESSION_KINDS];
  const isOpen = (name: WindowName) => core.stateOf(name) !== "hidden";
  const groups = $derived(windowGroups(filter, isOpen));

  const lightsNow = $derived(lightsLine(lights.status, settings.value.lights));
  /** What a page is set to now, and whether it needs you. */
  const now = $derived<Record<GeneralPage, { text: string; warn: boolean }>>({
    setup: { text: setups.current?.name ?? "", warn: setups.needsAttention },
    sync: {
      text: i18n.t(settings.value.syncEnabled ? "sync.on" : "sync.off"),
      warn: live.connection?.kind === "connected" && syncChip(settings.value.syncEnabled, live.sync?.state).tone === "warn",
    },
    text: { text: `${settings.value.textSize} px`, warn: false },
    lights: { text: i18n.t(lightsShort(lightsNow)), warn: lightsNow.tone === "warn" },
    phone: { text: i18n.t(phone.status?.enabled ? "lights.short.on" : "lights.short.off"), warn: phone.status?.error === "port" },
  });

  /** Only what is out of the ordinary; open or closed is what the switch says. */
  function attention(name: WindowName): string {
    const state = core.stateOf(name);
    if (state === "moving" || state === "covered") return i18n.t(`config.state.${state}`);
    return state === "shown" && !fitsFilter(name, filter) ? i18n.t("config.useful.notNow") : "";
  }
</script>

<nav class="side" aria-label={i18n.t("config.nav")}>
  <ul>
    {#each GENERAL_PAGES as name (name)}
      <li class="item" class:selected={page === name}>
        <button class="pick" id="page-{name}" aria-current={page === name ? "page" : undefined} onclick={() => onselect(name)}>
          <span class="tile-icon"><Icon d={PAGE_ICONS[name]} size={22} /></span>
          <span class="name">{i18n.t(`config.page.${name}`)}</span>
          <span class="now" class:warn={now[name].warn}>{#if now[name].warn}<span class="dot"></span>{/if}<span class="now-text">{now[name].text}</span></span>
        </button>
      </li>
    {/each}
  </ul>

  <div class="windows">
    <div class="windows-title">
      <h2>{i18n.t("config.overlayWindows")}</h2>
      <span class="muted">{i18n.t("config.shownCount", { n: core.shownCount, total: WINDOW_NAMES.length })}</span>
    </div>
    <div class="segmented filter" role="group" aria-label={i18n.t("config.filter")}>
      {#each FILTERS as f (f)}
        <button aria-pressed={filter === f} title={f === "race" ? i18n.t("config.useful.sprint") : undefined} onclick={() => onfilter(f)}>{i18n.t(f === "all" ? "config.filter.all" : `config.profile.${f}`)}</button>
      {/each}
    </div>
  </div>

  {#each groups as { group, names } (group)}
    <h3 id="group-{group}">{i18n.t(`config.group.${group}`)}</h3>
    <ul aria-labelledby="group-{group}">
      {#each names as name (name)}
        {@const label = i18n.t(`config.window.${name}`)}
        {@const note = attention(name)}
        <li class="item window" id="tile-{name}" class:selected={page === name} class:closed={!isOpen(name)}>
          <button class="pick" aria-current={page === name ? "page" : undefined} aria-label={i18n.t("config.details", { name: label })} aria-describedby={note ? `note-${name}` : undefined} onclick={() => onselect(name)}>
            <span class="tile-icon"><Icon d={TILE_ICONS[name]} size={22} /></span>
            <span class="name">{label}</span>
            {#if note}<span class="now warn" title={note}><span class="dot"></span><span class="unseen" id="note-{name}">{note}</span></span>{/if}
          </button>
          {#if name === "driver"}
            <Switch on={core.driversVisible > 0} {label} title={driverSwitchTitle} onclick={toggleDrivers} />
          {:else}
            <Switch on={core.visible[name] === true} {label} onclick={() => core.toggle(name)} />
          {/if}
        </li>
      {/each}
    </ul>
  {/each}
</nav>

<style>
  .side {
    box-sizing: border-box;
    min-width: 0;
    padding: 8px;
    background: var(--c-card);
    border: 1px solid var(--c-line);
    border-radius: 10px;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    border-radius: 7px;
  }
  .item.window {
    padding-right: 8px;
  }
  .item:hover,
  .item.selected {
    background: var(--c-sel);
  }
  .item.closed .pick {
    color: var(--c-muted);
  }
  .item.closed .tile-icon {
    color: inherit;
  }
  .item.selected .pick,
  .item.selected .tile-icon {
    color: var(--c-link);
  }
  .pick {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    min-height: 38px;
    padding: 4px 2px 4px 10px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    text-align: left;
  }
  .item:not(.window) .pick {
    padding-right: 10px;
  }
  .name {
    flex: 1 1 auto;
    font-weight: 500;
    line-height: 1.3;
  }
  .now {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    font-size: 13px;
    color: var(--c-muted);
  }
  .now-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .now.warn {
    color: var(--c-warn-text);
  }
  .windows {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: 8px;
    padding: 14px 2px 2px;
    border-top: 1px solid var(--c-line);
  }
  .windows-title {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 2px 8px;
    padding: 0 8px;
  }
  .filter button {
    flex: 1 1 auto;
    padding: 0 5px;
    font-size: 12.5px;
  }
  h3 {
    margin: 0;
    padding: 12px 10px 4px;
    font-size: 12px;
    font-weight: 500;
    color: var(--c-muted);
  }
  /* Read out, not shown: the dot has it as its title. */
  .unseen {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
