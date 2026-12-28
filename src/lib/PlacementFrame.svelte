<script lang="ts">
  import { i18n } from "./i18n/i18n.svelte";
  import { edgeResize, type Edge } from "./resize";

  // Drawn over the whole window while it is being placed: a clear frame, handles
  // on every edge and corner, and a bar with the hint and a button to lock it.
  // The parent window element must have `data-tauri-drag-region` so dragging moves it.
  let {
    name,
    min,
    onfinish,
  }: { name: string; min: { width: number; height: number }; onfinish: () => void } = $props();

  const EDGES: Edge[] = ["n", "s", "e", "w", "ne", "nw", "se", "sw"];

  function onKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" || event.key === "Enter") {
      event.preventDefault();
      onfinish();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="frame" aria-hidden="true"></div>
{#each EDGES as edge (edge)}
  <div class="handle {edge}" {@attach edgeResize(() => ({ edge, min }))} aria-hidden="true"></div>
{/each}
<div class="panel" title={name}>
  <button onclick={onfinish}>{i18n.t("placing.done")}</button>
  <span class="hint">{i18n.t("placing.hint")}</span>
</div>

<style>
  .frame {
    pointer-events: none;
    position: absolute;
    inset: 0;
    border: 3px solid var(--placing);
    border-radius: 10px;
    background: rgba(20, 20, 20, 0.55);
    box-shadow: inset 0 0 0 1px var(--shade);
  }
  /* The Done button always stays visible; the hint is shortened when there is little room. */
  .panel {
    position: absolute;
    right: 30px;
    bottom: 12px;
    left: 30px;
    margin-left: auto;
    width: fit-content;
    max-width: calc(100% - 60px);
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 8px;
    border-radius: 8px;
    background: rgba(0, 0, 0, 0.9);
    color: var(--text);
    font-size: 12px;
    pointer-events: none;
  }
  .panel .hint {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .panel button {
    flex: none;
    pointer-events: auto !important;
    padding: 3px 10px;
    border: 0;
    border-radius: 6px;
    background: #238542;
    color: var(--text);
    font: inherit;
    font-weight: 700;
    cursor: pointer;
  }
  .handle {
    position: absolute;
    /* Overlay pages switch off pointer events on their children; handles need them. */
    pointer-events: auto !important;
  }
  .handle.n,
  .handle.s {
    left: 16px;
    right: 16px;
    height: 12px;
    cursor: ns-resize;
  }
  .handle.e,
  .handle.w {
    top: 16px;
    bottom: 16px;
    width: 12px;
    cursor: ew-resize;
  }
  .handle.n {
    top: 0;
  }
  .handle.s {
    bottom: 0;
  }
  .handle.e {
    right: 0;
  }
  .handle.w {
    left: 0;
  }
  .handle.ne,
  .handle.nw,
  .handle.se,
  .handle.sw {
    width: 24px;
    height: 24px;
    background: var(--placing);
    border: 2px solid #000;
    box-sizing: border-box;
  }
  .handle.ne {
    top: 0;
    right: 0;
    cursor: nesw-resize;
    border-top-right-radius: 10px;
  }
  .handle.nw {
    top: 0;
    left: 0;
    cursor: nwse-resize;
    border-top-left-radius: 10px;
  }
  .handle.se {
    bottom: 0;
    right: 0;
    cursor: nwse-resize;
    border-bottom-right-radius: 10px;
  }
  .handle.sw {
    bottom: 0;
    left: 0;
    cursor: nesw-resize;
    border-bottom-left-radius: 10px;
  }
  /* A low window: everything within its height, with room left in the middle to drag. */
  @media (max-height: 56px) {
    .panel {
      top: 0;
      bottom: 0;
      height: fit-content;
      margin-block: auto;
      padding: 1px 6px;
      font-size: 11px;
    }
    .panel button {
      padding: 1px 8px;
    }
    .handle.n,
    .handle.s {
      height: 5px;
    }
    .handle.ne,
    .handle.nw,
    .handle.se,
    .handle.sw {
      width: 12px;
      height: 50%;
      max-height: 24px;
    }
  }
</style>
