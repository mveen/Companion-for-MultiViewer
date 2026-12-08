<script lang="ts">
  // The frame of the data windows: a title bar (drag it to move the window), the
  // content, and the placing frame. `interactive` windows keep their buttons
  // usable while locked; there only the title bar unlocks and moves.
  import { onMount, type Snippet } from "svelte";
  import { live } from "$lib/live.svelte";
  import { createPlacing } from "$lib/placing.svelte";
  import PlacementFrame from "$lib/PlacementFrame.svelte";
  import { settings } from "$lib/settings.svelte";
  import "$lib/overlay.css";

  let {
    label,
    name,
    min,
    right = "",
    scale = [26, 30],
    interactive = false,
    children,
  }: {
    label: string;
    name: string;
    min: { width: number; height: number };
    right?: string;
    /** Window width and height measured in text sizes. */
    scale?: [number, number];
    interactive?: boolean;
    children: Snippet;
  } = $props();

  // The label of a window never changes while its page lives.
  // svelte-ignore state_referenced_locally
  const place = createPlacing(label);

  onMount(() => {
    const stopPlacing = place.start();
    const stopLive = live.start();
    const stopSettings = settings.start();
    return () => {
      stopPlacing();
      stopLive();
      stopSettings();
    };
  });
</script>

<main data-tauri-drag-region>
  <div class="body" class:interactive style="font-size: min({100 / scale[0]}cqw, {100 / scale[1]}cqh)" data-tauri-drag-region>
    <header data-tauri-drag-region>
      <h1>{name}</h1>
      <span>{right}</span>
    </header>
    <div class="content">{@render children()}</div>
  </div>
  {#if place.placing}
    <PlacementFrame {name} {min} onfinish={place.finish} />
  {/if}
</main>

<style>
  main {
    height: 100vh;
    container-type: size;
    overflow: hidden;
    background: var(--panel);
    color: var(--text);
    cursor: grab;
  }
  .body {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .body:not(.interactive) > * {
    pointer-events: none;
  }
  header {
    flex: none;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1em;
    padding: 0.55em 0.8em;
    background: var(--panel-raised);
    border-left: 3px solid var(--f1-red);
    font-weight: 700;
    text-transform: uppercase;
    white-space: nowrap;
  }
  header h1,
  header span {
    pointer-events: none;
    margin: 0;
    font-size: 1em;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  header span {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  .content {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .content :global(.empty) {
    margin: auto;
    padding: 1em;
    text-align: center;
    color: var(--text-muted);
  }
</style>
