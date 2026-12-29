<script lang="ts">
  // The one text size that all windows with fixed text share, and the fonts.
  import { i18n } from "../i18n/i18n.svelte";
  import { settings } from "../settings.svelte";
  import { followsWindow, TEXT_SIZE_MAX, TEXT_SIZE_MIN } from "../textSize";
  import { WINDOW_NAMES } from "../windows";
  import FontsPanel from "./FontsPanel.svelte";
  import Stepper from "./Stepper.svelte";

  const fixed = $derived(WINDOW_NAMES.filter((name) => !followsWindow(settings.value.textFollowsWindow, name)));
</script>

<section class="panel page" aria-labelledby="text-title">
  <h2 id="text-title">{i18n.t("text.title")}</h2>
  <p class="intro">{i18n.t("text.hint")}</p>
  <div class="row">
    <span id="text-size">{i18n.t("text.fixed")}</span>
    <Stepper id="text-size" value={settings.value.textSize} min={TEXT_SIZE_MIN} max={TEXT_SIZE_MAX} unit="px" set={(n) => Number.isFinite(n) && settings.update({ textSize: n })} />
  </div>
  <p class="muted">
    {#if fixed.length}{i18n.t("text.usedBy", { list: fixed.map((name) => i18n.t(`config.window.${name}`)).join(", ") })}{:else}{i18n.t("text.usedByNone")}{/if}
  </p>
</section>
<FontsPanel />

<style>
  section {
    margin-bottom: 16px;
  }
</style>
