<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { exampleCrashes, MOVE_MODE_EVENT, safeColor } from "$lib/crash";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live } from "$lib/live.svelte";
  import { resizeGrip } from "$lib/resize";
  import { settings } from "$lib/settings.svelte";
  import "$lib/overlay.css";

  // "Position mode": the configuration window switches it on so you can drag
  // and resize this window. Otherwise it is invisible and lets clicks through.
  let moveMode = $state(false);
  // After choosing an area the window shows itself for a moment, so you can see
  // where it ended up. Then it is invisible again.
  const PREVIEW_MS = 3000;
  let preview = $state(false);

  onMount(() => {
    const stopLive = live.start();
    const stopSettings = settings.start();
    let alive = true;
    let previewTimer: ReturnType<typeof setTimeout> | undefined;
    const stops: Array<() => void> = [];
    const keep = (unlisten: () => void) => {
      if (alive) stops.push(unlisten);
      else unlisten();
    };
    void listen<boolean>(MOVE_MODE_EVENT, (e) => {
      const on = e.payload === true;
      // Leaving position mode: remember where the window now is.
      if (moveMode && !on) {
        void invoke("save_overlay_geometry", { label: "crash" }).catch(() => {});
      }
      moveMode = on;
    }).then(keep);
    void listen<string>("overlay-placed", (e) => {
      if (e.payload !== "crash") return;
      preview = true;
      clearTimeout(previewTimer);
      previewTimer = setTimeout(() => (preview = false), PREVIEW_MS);
    }).then(keep);
    return () => {
      alive = false;
      clearTimeout(previewTimer);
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
      : moveMode || preview
        ? exampleCrashes(i18n.t("crash.example"))
        : [],
  );
</script>

<main class="crash" class:move={moveMode || preview} data-tauri-drag-region style="--rows: {rows.length + 1}">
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
    <div class="hint">{i18n.t("crash.moveHint")}</div>
    <div class="grip" use:resizeGrip={{ width: 200, height: 120 }} aria-hidden="true"></div>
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
    background: rgba(0, 0, 0, 0.35);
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

  .hint {
    position: absolute;
    left: 10px;
    bottom: 8px;
    font-size: 12px;
    font-weight: 600;
    text-shadow: 0 0 3px #000;
  }
  .grip {
    pointer-events: auto !important;
    position: absolute;
    right: 0;
    bottom: 0;
    width: 22px;
    height: 22px;
    cursor: nwse-resize;
    border-radius: 0 0 8px 0;
    background: linear-gradient(
      135deg,
      transparent 55%,
      rgba(255, 255, 255, 0.85) 55%,
      rgba(255, 255, 255, 0.85) 65%,
      transparent 65%,
      transparent 75%,
      rgba(255, 255, 255, 0.85) 75%,
      rgba(255, 255, 255, 0.85) 85%,
      transparent 85%
    );
  }
</style>
