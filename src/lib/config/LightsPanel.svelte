<script lang="ts">
  // The lights in one line of the settings window. They have nothing to do with the
  // overlay windows, so they have a place of their own.
  import { i18n } from "../i18n/i18n.svelte";
  import { lightsLine, situationKey } from "../lights";
  import { settings } from "../settings.svelte";
  import { lights } from "./lights.svelte";
  import Switch from "./Switch.svelte";
  import type { View } from "./view";

  let { showView }: { showView: (view: View) => void } = $props();

  const now = $derived(settings.value.lights);
  const line = $derived(lightsLine(lights.status, now));
  const complete = $derived(!!lights.status?.bridge && now.base !== null);
</script>

<section class="panel lights" aria-labelledby="lights-title">
  <Switch
    on={now.enabled}
    labelledby="lights-title"
    disabled={!complete && !now.enabled}
    title={complete ? "" : i18n.t("lights.line.incomplete")}
    onclick={() => lights.update({ enabled: !now.enabled })}
  />
  <div class="grow">
    <h2 id="lights-title">{i18n.t("lights.title")}</h2>
    <p class="say" class:ok={line.tone === "ok"} class:warn={line.tone === "warn"} role="status">
      <span class="dot"></span>
      <span>{i18n.t(line.key, { situation: line.situation ? i18n.t(situationKey(line.situation)) : "" })}</span>
    </p>
  </div>
  <button class="ghost" id="lights-open" onclick={() => showView("lights")}>{i18n.t("lights.open")}</button>
</section>

<style>
  .lights {
    flex-direction: row;
    align-items: center;
    gap: 14px;
  }
  .say {
    margin-top: 3px;
  }
  @media (max-width: 760px) {
    .lights {
      order: 5;
    }
  }
</style>
