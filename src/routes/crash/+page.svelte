<script lang="ts">
  import { onMount } from "svelte";
  import { exampleCrashes, safeColor } from "$lib/crash";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live } from "$lib/live.svelte";
  import { createPlacing } from "$lib/placing.svelte";
  import PlacementFrame from "$lib/PlacementFrame.svelte";
  import { settings } from "$lib/settings.svelte";
  import "$lib/overlay.css";

  // Placing mode (started from the configuration window): the window is clearly
  // visible, you drag it to move it and drag its edges to resize it, and Esc locks
  // it. Otherwise it is invisible; a click on it unlocks it again.
  const place = createPlacing("crash");
  const MIN = { width: 200, height: 120 };

  onMount(() => {
    const stopLive = live.start();
    const stopSettings = settings.start();
    const stopPlacing = place.start();
    return () => {
      stopPlacing();
      stopLive();
      stopSettings();
    };
  });

  const connected = $derived(live.connection?.kind === "connected");
  const rows = $derived(
    live.crashes.length > 0 && connected && !place.placing
      ? live.crashes
      : place.placing
        ? exampleCrashes(i18n.t("crash.example"))
        : [],
  );
</script>

<main class="crash" data-tauri-drag-region style="--rows: {rows.length + 1}">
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
  {#if place.placing}
    <PlacementFrame name={i18n.t("window.crash")} min={MIN} onfinish={place.finish} />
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
    /* Looks transparent, but is just solid enough to catch a click anywhere. */
    background: rgba(0, 0, 0, 0.004);
    color: #fff;
    overflow: hidden;
  }
  .crash > * {
    pointer-events: none;
  }

  /* The text is as large as the window allows: it follows the width and, with
     many names, the height. */
  .stack {
    position: relative;
    z-index: 1;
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
</style>
