<script lang="ts">
  import { i18n } from "../i18n/i18n.svelte";
  import { settings } from "../settings.svelte";
  import { followsWindow, TEXT_SIZE_MAX, TEXT_SIZE_MIN } from "../textSize";
  import type { WindowName } from "../windows";
  import Stepper from "./Stepper.svelte";

  let { kind }: { kind: WindowName } = $props();
  const follows = $derived(followsWindow(settings.value.textFollowsWindow, kind));

  function setFollows(kind: string, value: boolean) {
    settings.update({ textFollowsWindow: { ...settings.value.textFollowsWindow, [kind]: value } });
  }
</script>

<div class="row text-mode">
  <div class="row-line">
    <span id="t-{kind}">{i18n.t("text.title")}</span>
    <div class="segmented" role="group" aria-labelledby="t-{kind}">
      <button aria-pressed={follows} onclick={() => setFollows(kind, true)}>{i18n.t("config.textMode.follow")}</button>
      <button aria-pressed={!follows} onclick={() => setFollows(kind, false)}>{i18n.t("config.textMode.fixedShort")}</button>
    </div>
  </div>
  {#if !follows}
    <div class="sub-row">
      <span id="ts-{kind}">{i18n.t("config.textMode.size")}</span>
      <Stepper id={`ts-${kind}`} value={settings.value.textSize} min={TEXT_SIZE_MIN} max={TEXT_SIZE_MAX} unit="px" set={(n) => Number.isFinite(n) && settings.update({ textSize: n })} />
    </div>
  {/if}
</div>

<style>
  .row.text-mode {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
    padding: 8px 0 10px;
  }
  .row-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .sub-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 10px 8px 12px;
    border-radius: 8px;
    background: var(--c-bg);
    font-size: 13px;
    color: var(--c-muted);
  }
</style>
