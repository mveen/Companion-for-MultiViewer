<script lang="ts">
  // The lights in one row below the list of windows. They have nothing to do with the
  // overlay windows and few people need them, so they get a small place of their own.
  import { LIGHTS_ICON } from "../configIcons";
  import { i18n } from "../i18n/i18n.svelte";
  import { lightsLine, lightsShort, situationKey } from "../lights";
  import { settings } from "../settings.svelte";
  import Icon from "./Icon.svelte";
  import { lights } from "./lights.svelte";
  import Switch from "./Switch.svelte";
  import type { View } from "./view";

  let { showView }: { showView: (view: View) => void } = $props();

  const now = $derived(settings.value.lights);
  const line = $derived(lightsLine(lights.status, now));
  const complete = $derived(!!lights.status?.bridge && now.base !== null);
  const full = $derived(i18n.t(line.key, { situation: line.situation ? i18n.t(situationKey(line.situation)) : "" }));
</script>

<section class="lights" class:off={!now.enabled} aria-labelledby="lights-title">
  <button class="pick" id="lights-open" aria-label={i18n.t("config.details", { name: i18n.t("lights.title") })} aria-describedby="lights-state" title={full} onclick={() => showView("lights")}>
    <span class="tile-icon"><Icon d={LIGHTS_ICON} size={22} /></span>
    <span class="name" id="lights-title">{i18n.t("lights.title")}</span>
    <span class="say" class:ok={line.tone === "ok"} class:warn={line.tone === "warn"} id="lights-state">
      <span class="dot"></span>
      <span>{i18n.t(lightsShort(line))}</span>
    </span>
    <span class="switch-space"></span>
    <span class="chev" aria-hidden="true"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 6l6 6l-6 6" /></svg></span>
  </button>
  <div class="row-switch">
    <Switch
      on={now.enabled}
      labelledby="lights-title"
      disabled={!complete && !now.enabled}
      title={complete ? "" : i18n.t("lights.line.incomplete")}
      onclick={() => lights.update({ enabled: !now.enabled })}
    />
  </div>
</section>

<style>
  /* Lined up with the rows of the window list above it. */
  .lights {
    position: relative;
    margin-top: 16px;
    background: var(--c-card);
    border: 1px solid var(--c-line);
    border-radius: 10px;
    overflow: hidden;
  }
  .pick {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr) minmax(118px, auto) 40px 16px;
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
  .name {
    font-weight: 500;
    font-size: 14px;
    line-height: 1.3;
  }
  .off .name,
  .off .tile-icon {
    color: var(--c-muted);
  }
  .chev {
    line-height: 0;
    color: var(--c-muted);
  }
  .row-switch {
    position: absolute;
    top: 50%;
    right: 40px;
    transform: translateY(-50%);
  }
  @media (max-width: 760px) {
    /* Below the list and its legend. */
    .lights {
      order: 1001;
      margin-top: 0;
      border-radius: 8px;
    }
    .pick {
      grid-template-columns: 22px minmax(0, 1fr) minmax(128px, auto) 40px 16px;
    }
  }
  @media (max-width: 480px) {
    .pick {
      grid-template-columns: 22px minmax(0, 1fr) auto 40px 16px;
    }
  }
</style>
