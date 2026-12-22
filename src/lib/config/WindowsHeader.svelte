<script lang="ts">
  // "Overlay windows": how many are open, and what you can do with all of them at once.
  import { bulkTargets } from "../bulk";
  import { i18n } from "../i18n/i18n.svelte";
  import { WINDOW_NAMES } from "../windows";
  import { core } from "./core.svelte";

  const anyPlacing = $derived(core.placing.length > 0);
  const arrangeDisabled = $derived(core.busy || bulkTargets("arrange", core).length === 0);
</script>

<section class="windows-head" aria-labelledby="windows-title">
  <div>
    <h2 id="windows-title">{i18n.t("config.overlayWindows")} <span class="count">· {i18n.t("config.shownCount", { n: core.shownCount, total: WINDOW_NAMES.length })}</span></h2>
    <p class="note" class:attention={anyPlacing}>
      {#if anyPlacing}{i18n.t("config.arrangeHint")}{:else if core.shownCount === 0}{i18n.t("config.arrangeEmpty")}{:else}{i18n.t("config.arrangeNote")}{/if}
    </p>
  </div>
  <div class="group">
    {#if anyPlacing}
      <button class="primary" disabled={core.busy} onclick={() => core.all("lock")}>{i18n.t("config.arrangeDone")}</button>
    {:else}
      <button class="ghost" disabled={arrangeDisabled} onclick={() => core.all("arrange")}>{i18n.t("config.arrangeTitle")}</button>
    {/if}
    <button class="ghost" disabled={core.busy || bulkTargets("open", core, core.emptySlots).length === 0} onclick={() => core.all("open")}>{i18n.t("config.showAll")}</button>
    <button class="ghost" disabled={core.busy || bulkTargets("close", core).length === 0} onclick={() => core.all("close")}>{i18n.t("config.hideAll")}</button>
  </div>
</section>

<style>
  .windows-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 16px;
  }
  .windows-head .group {
    flex: 0 1 auto;
  }
  .count {
    font-family: "Lexend", sans-serif;
    font-weight: 400;
    color: var(--c-muted);
  }
  .note {
    margin-top: 3px;
    font-size: 13px;
    color: var(--c-muted);
  }
  .note.attention {
    color: var(--c-warn-text);
  }
  @media (max-width: 760px) {
    .windows-head {
      order: 3;
    }
  }
</style>
