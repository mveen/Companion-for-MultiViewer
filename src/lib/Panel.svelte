<script lang="ts">
  // The frame of the data windows: a title bar (drag it to move the window), the
  // content, and the placing frame. `interactive` windows keep their buttons
  // usable while locked; there only the title bar unlocks and moves. Once
  // unlocked, every window can be dragged from anywhere.
  import { onMount, type Snippet } from "svelte";
  import { i18n } from "./i18n/i18n.svelte";
  import { live } from "./live.svelte";
  import { createPlacing } from "./placing.svelte";
  import PlacementFrame from "./PlacementFrame.svelte";
  import { settings } from "./settings.svelte";
  import { followsWindow } from "./textSize";
  import "./overlay.css";

  let {
    label,
    name,
    min,
    right = "",
    badge = null,
    guest = null,
    scale = [26, 30],
    interactive = false,
    hug = false,
    children,
  }: {
    label: string;
    name: string;
    min: { width: number; height: number };
    right?: string;
    /** A short status label next to the window name, e.g. "Pit". `outline`: the quieter look. */
    badge?: { text: string; outline?: boolean } | null;
    /** The window shows something else for a while: `name` becomes a button that ends that. */
    guest?: { hint: string; back: () => void } | null;
    /** Window width and height measured in text sizes. */
    scale?: [number, number];
    interactive?: boolean;
    /** The panel stops below its content; what is left of the window is see-through. */
    hug?: boolean;
    children: Snippet;
  } = $props();

  // The label of a window never changes while its page lives.
  // svelte-ignore state_referenced_locally
  const place = createPlacing(label);

  // Either the text grows and shrinks with the window, or it keeps the fixed size
  // from the configuration window and the content scrolls when it does not fit.
  const follows = $derived(followsWindow(settings.value.textFollowsWindow, label));
  const fontSize = $derived(
    follows ? `min(${100 / scale[0]}cqw, ${100 / scale[1]}cqh)` : `${settings.value.textSize}px`,
  );
  let content: HTMLElement | undefined = $state();

  // Locked windows pass presses on to the window (a click unlocks it), so the
  // content itself never gets the scroll wheel: scroll it from here.
  function onwheel(event: WheelEvent) {
    if (follows || interactive || !content) return;
    content.scrollBy({ top: event.deltaY, left: 0 });
  }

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

<main class={{ hug: hug && !place.placing }} data-tauri-drag-region {onwheel}>
  <div class={["body", { interactive, placing: place.placing, fixed: !follows }]} style="font-size: {fontSize}" data-tauri-drag-region>
    <header data-tauri-drag-region>
      <div class="title">
        {#if guest}<h1><button data-no-unlock title={guest.hint} aria-label={`${name} · ${guest.hint}`} onclick={guest.back}><span aria-hidden="true">✕</span> {name}</button></h1>
        {:else}<h1>{name}</h1>{/if}
        {#if live.stalled}<b class="badge outline">{i18n.t("panel.stalled")}</b>{/if}
        {#if badge}<b class={["badge", { outline: badge.outline }]}>{badge.text}</b>{/if}
      </div>
      <span>{right}</span>
    </header>
    <div class="content" bind:this={content}>{@render children()}</div>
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
  .hug {
    background: transparent;
  }
  .hug .body {
    height: auto;
    max-height: 100%;
    background: var(--panel);
  }
  .hug .content {
    flex: 0 1 auto;
  }
  /* The user lets the text grow and shrink with the window: then everything keeps its proportions. */
  .body:not(.fixed) {
    --size-small: 0.85em;
    --size-label: 0.75em;
  }
  /* Presses fall through to the body, which is a drag region: only the pressed element itself counts as one. */
  .body:not(.interactive) > *,
  .body.placing > * {
    pointer-events: none;
  }
  /* Names you can click and buttons also work in a window that is otherwise only for looking. */
  .body:not(.placing) :global([data-no-unlock]) {
    pointer-events: auto;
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
  /* The cross comes first, so that it is there when the name is cut short. */
  header h1 button {
    display: block;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    padding: 0 0.45em;
    border: 0;
    border-radius: var(--corner);
    background: var(--text);
    color: var(--ink);
    font: inherit;
    text-transform: inherit;
    cursor: pointer;
  }
  header h1 button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
  }
  /* The name may be cut short, the status label never. */
  header .title {
    display: flex;
    align-items: center;
    gap: 0.5em;
    min-width: 0;
    pointer-events: none;
  }
  header .badge {
    flex: none;
    padding: 0 0.45em;
    line-height: 1.3;
    border: 1px solid var(--pit-orange);
    border-radius: var(--corner);
    background: var(--pit-orange);
    color: var(--ink);
  }
  header .badge.outline {
    background: transparent;
    color: var(--pit-orange);
  }
  header > span {
    flex: none;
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
  /* Fixed text size: what does not fit scrolls, with a thin bar so you can see there is more. */
  .fixed .content {
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--text-muted) transparent;
  }
  /* Parts keep their natural height (instead of being squeezed and cut off), so they scroll. */
  .fixed:not(.interactive) .content > :global(*) {
    flex-shrink: 0;
  }
  .fixed .content::-webkit-scrollbar {
    width: 6px;
  }
  .fixed .content::-webkit-scrollbar-thumb {
    border-radius: 3px;
    background: var(--text-muted);
  }
  .content :global(.empty) {
    margin: auto;
    padding: 1em;
    text-align: center;
    color: var(--text-muted);
  }
</style>
