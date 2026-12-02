<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { emit, listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { exampleCrashes, MOVE_DONE_EVENT, MOVE_MODE_EVENT, safeColor } from "$lib/crash";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live } from "$lib/live.svelte";
  import { edgeResize, type Edge } from "$lib/resize";
  import { settings } from "$lib/settings.svelte";
  import "$lib/overlay.css";

  // "Position mode": the configuration window switches it on. The window is then
  // visible, you drag it to move it and drag its edges or corners to resize it,
  // and Esc (or the Done button) locks it. Otherwise it is invisible and lets
  // clicks through.
  let moveMode = $state(false);
  const MIN = { width: 200, height: 120 };
  const EDGES: Edge[] = ["n", "s", "e", "w", "ne", "nw", "se", "sw"];

  /** Lock the window: remember where it is and make it click-through again. */
  function finish() {
    if (!moveMode) return;
    moveMode = false;
    void invoke("save_overlay_geometry", { label: "crash" }).catch(() => {});
    void emit(MOVE_DONE_EVENT).catch(() => {});
  }

  function onKeydown(event: KeyboardEvent) {
    if (moveMode && (event.key === "Escape" || event.key === "Enter")) {
      event.preventDefault();
      finish();
    }
  }

  onMount(() => {
    const stopLive = live.start();
    const stopSettings = settings.start();
    let alive = true;
    const stops: Array<() => void> = [];
    const keep = (unlisten: () => void) => {
      if (alive) stops.push(unlisten);
      else unlisten();
    };
    void listen<boolean>(MOVE_MODE_EVENT, (e) => {
      const on = e.payload === true;
      if (moveMode && !on) {
        // Switched off from the configuration window: lock and remember.
        void invoke("save_overlay_geometry", { label: "crash" }).catch(() => {});
      }
      moveMode = on;
      // Esc only reaches a window that has the keyboard focus.
      if (on) void getCurrentWindow().setFocus().catch(() => {});
    }).then(keep);
    return () => {
      alive = false;
      stops.forEach((stop) => stop());
      stopLive();
      stopSettings();
    };
  });

  $effect(() => {
    void getCurrentWindow()
      .setIgnoreCursorEvents(!moveMode)
      .catch(() => {});
  });

  const connected = $derived(live.connection?.kind === "connected");
  const rows = $derived(
    live.crashes.length > 0 && connected
      ? live.crashes
      : moveMode
        ? exampleCrashes(i18n.t("crash.example"))
        : [],
  );
</script>

<svelte:window onkeydown={onKeydown} />

<main class="crash" class:move={moveMode} data-tauri-drag-region style="--rows: {rows.length + 1}">
  {#if rows.length > 0}
    <div class="stack">
      <div class="title">{i18n.t("crash.title")}</div>
      {#each rows as row (row.id)}
        <div class="row" class:flash={row.id > 0} style="--team: {safeColor(row.color)}">
          {row.name}
        </div>
      {/each}
    </div>
  {/if}
  {#if moveMode}
    {#each EDGES as edge (edge)}
      <div class="handle {edge}" use:edgeResize={{ edge, min: MIN }} aria-hidden="true"></div>
    {/each}
    <div class="panel">
      <span>{i18n.t("crash.moveHint")}</span>
      <button onclick={finish}>{i18n.t("crash.moveDone")}</button>
    </div>
  {/if}
</main>

<style>
  .crash {
    position: relative;
    box-sizing: border-box;
    height: 100vh;
    container-type: size;
    padding: 6px;
    border-radius: 10px;
    background: transparent;
    color: #fff;
    overflow: hidden;
  }
  .crash > * {
    pointer-events: none;
  }
  .crash.move {
    background: rgba(0, 0, 0, 0.5);
    outline: 2px dashed rgba(255, 255, 255, 0.75);
    outline-offset: -2px;
    cursor: grab;
  }

  /* The text is as large as the window allows: it follows the width and, with
     many names, the height. */
  .stack {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.2em;
    max-width: 100%;
    font-size: clamp(14px, min(7.5cqw, calc(100cqh / (var(--rows) * 1.75))), 64px);
  }
  .title {
    padding: 0.12em 0.6em;
    border-radius: 0.25em;
    background: #d3202a;
    font-size: 0.5em;
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .row {
    box-sizing: border-box;
    max-width: 100%;
    padding: 0.1em 0.5em 0.1em 0.4em;
    border-left: 0.28em solid var(--team);
    border-radius: 0.25em;
    background: rgba(0, 0, 0, 0.85);
    font-weight: 800;
    line-height: 1.15;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    box-shadow: 0 0 0 0.05em rgba(255, 255, 255, 0.3);
  }
  /* A new alert flashes for 2.5 seconds and then stays on, steady. */
  .flash {
    animation: blink 0.5s linear 5;
  }
  @keyframes blink {
    0%,
    49.9% {
      opacity: 1;
    }
    50%,
    100% {
      opacity: 0.1;
    }
  }

  .panel {
    pointer-events: none;
    position: absolute;
    left: 50%;
    bottom: 14px;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: calc(100% - 28px);
    padding: 6px 10px;
    border-radius: 8px;
    background: rgba(0, 0, 0, 0.8);
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
  }
  .panel button {
    pointer-events: auto;
    padding: 3px 10px;
    border: 0;
    border-radius: 6px;
    background: #2a9d4b;
    color: #fff;
    font: inherit;
    cursor: pointer;
  }

  /* Invisible hit areas along the edges and corners; the corners are visible. */
  .handle {
    pointer-events: auto !important;
    position: absolute;
  }
  .handle.n,
  .handle.s {
    left: 14px;
    right: 14px;
    height: 10px;
    cursor: ns-resize;
  }
  .handle.e,
  .handle.w {
    top: 14px;
    bottom: 14px;
    width: 10px;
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
    width: 22px;
    height: 22px;
    border: 4px solid #fff;
    box-sizing: border-box;
    filter: drop-shadow(0 0 2px #000);
  }
  .handle.ne {
    top: 0;
    right: 0;
    cursor: nesw-resize;
    border-left: 0;
    border-bottom: 0;
    border-top-right-radius: 10px;
  }
  .handle.nw {
    top: 0;
    left: 0;
    cursor: nwse-resize;
    border-right: 0;
    border-bottom: 0;
    border-top-left-radius: 10px;
  }
  .handle.se {
    bottom: 0;
    right: 0;
    cursor: nwse-resize;
    border-left: 0;
    border-top: 0;
    border-bottom-right-radius: 10px;
  }
  .handle.sw {
    bottom: 0;
    left: 0;
    cursor: nesw-resize;
    border-right: 0;
    border-top: 0;
    border-bottom-left-radius: 10px;
  }
</style>
