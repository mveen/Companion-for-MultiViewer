<script lang="ts">
  import { i18n } from "../i18n/i18n.svelte";
  import { settings } from "../settings.svelte";
  import { followsWindow } from "../textSize";
  import type { WindowName } from "../windows";

  type Props = { kind: WindowName; onshared: () => void };
  let { kind, onshared }: Props = $props();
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
    <p class="row-note">
      {i18n.t("config.textMode.shared", { size: settings.value.textSize })}
      <button class="link" onclick={onshared}>{i18n.t("config.textMode.change")}</button>
    </p>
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
  .link {
    font-size: 12px;
  }
</style>
