<script lang="ts">
  // What you can do with all windows at once.
  import { bulkTargets } from "../bulk";
  import { fitsFilter, type WindowFilter } from "../configView";
  import { i18n } from "../i18n/i18n.svelte";
  import { WINDOW_LABELS, WINDOW_NAMES, type WindowName } from "../windows";
  import { core } from "./core.svelte";

  let { filter }: { filter: WindowFilter } = $props();

  const anyPlacing = $derived(core.placing.length > 0);
  const arrangeDisabled = $derived(core.busy || bulkTargets("arrange", core).length === 0);
  /** With a filter on, only the windows useful in that session open. */
  const fitting = $derived(WINDOW_NAMES.filter((name) => fitsFilter(name, filter)));
  const skip = $derived(WINDOW_LABELS.filter((label) => !fitting.includes(label.replace(/^driver\d+$/, "driver") as WindowName)));
</script>

<div class="windows-bar">
  <p class={["note", { attention: anyPlacing }]}>
    {#if anyPlacing}{i18n.t("config.arrangeHint")}{:else if core.shownCount === 0}{i18n.t("config.arrangeEmpty")}{:else}{i18n.t("config.arrangeNote")}{/if}
  </p>
  <div class="group">
    {#if anyPlacing}
      <button class="primary" disabled={core.busy} onclick={() => core.all("lock")}>{i18n.t("config.arrangeDone")}</button>
    {:else}
      <button class="ghost" disabled={arrangeDisabled} onclick={() => core.all("arrange")}>{i18n.t("config.arrangeTitle")}</button>
    {/if}
    <button class="ghost" disabled={core.busy || bulkTargets("open", core, [...core.emptySlots, ...skip]).length === 0} onclick={() => core.all("open", skip)}>
      {filter === "all" ? i18n.t("config.showAll") : i18n.t("config.showThese", { n: fitting.length })}
    </button>
    <button class="ghost" disabled={core.busy || bulkTargets("close", core).length === 0} onclick={() => core.all("close")}>{i18n.t("config.hideAll")}</button>
  </div>
</div>

<style>
  .windows-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 16px;
  }
  .note {
    flex: 1 1 260px;
    font-size: 13px;
    color: var(--c-muted);
  }
  .note.attention {
    color: var(--c-warn-text);
  }
</style>
