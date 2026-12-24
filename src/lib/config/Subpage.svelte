<script lang="ts">
  // A page of the settings window that is not beside the sidebar (About, Shortcuts, Pit loss, Director): the
  // bar with the back button stays in view, and the page gets the keyboard. The look of its cards and
  // texts is in config.css (`.subpage`).
  import { onMount, type Snippet } from "svelte";
  import { i18n } from "../i18n/i18n.svelte";

  let {
    titleId,
    onback,
    nav,
    children,
  }: {
    /** The id of the heading that names this page. */
    titleId: string;
    onback: () => void;
    /** Beside the back button, such as links to the sections. */
    nav?: Snippet;
    children: Snippet;
  } = $props();

  let page = $state<HTMLElement>();
  /** The bar takes more lines in a narrow window; a section you jump to must stop below it. */
  let barHeight = $state(0);

  onMount(() => page?.focus({ preventScroll: true }));
</script>

<div class="subpage" bind:this={page} tabindex="-1" role="group" aria-labelledby={titleId} style:--bar="{barHeight}px">
  <div class="bar" bind:offsetHeight={barHeight}>
    <button class="back" onclick={onback}>
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
      {i18n.t("about.back")}
    </button>
    {@render nav?.()}
  </div>
  {@render children()}
</div>

<style>
  .subpage {
    display: flex;
    flex-direction: column;
    gap: 14px;
    outline: none;
  }
  .bar {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
    padding: 8px 0;
    background: var(--c-bg);
    border-bottom: 1px solid var(--c-line);
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 0 12px;
    background: var(--c-accent);
    color: var(--c-on-accent);
    border: 1px solid var(--c-accent-line);
    border-radius: 2px;
    font-weight: 600;
  }
</style>
