<script lang="ts">
  import { onMount } from "svelte";
  import { exampleCrashes, safeColor, splitName } from "../../lib/crash";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import { readableColour } from "../../lib/rcm";
  import { createPlacing } from "../../lib/placing.svelte";
  import PlacementFrame from "../../lib/PlacementFrame.svelte";
  import { settings } from "../../lib/settings.svelte";
  import { followsWindow } from "../../lib/textSize";
  import { minSize } from "../../lib/windows";
  import "../../lib/overlay.css";

  // Placing mode (started from the configuration window): the window is clearly
  // visible, you drag it to move it and drag its edges to resize it, and Esc locks
  // it. Otherwise it is invisible; a click on it unlocks it again.
  const place = createPlacing("crash");
  const MIN = minSize("crash");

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
  // Fixed text size: the driver's name is twice the app's text size.
  const fixedSize = $derived(
    followsWindow(settings.value.textFollowsWindow, "crash") ? null : settings.value.textSize * 2,
  );
</script>

<main class="crash" data-tauri-drag-region style="--rows: {Math.max(rows.length, 1)}">
  {#if rows.length > 0}
    <div class="stack" style={fixedSize ? `font-size: ${fixedSize}px` : undefined}>
      {#each rows as row (row.id)}
        {const name = $derived(splitName(row.name))}
        <div class={["row", { flash: row.id > 0 }]} style="--team: {readableColour(safeColor(row.color))}">
          <span class="label">{i18n.t("crash.stopped")}</span>
          {#if name.first}<span class="first">{name.first}</span>{/if}
          <span class="last">{name.last}</span>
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
    padding: 4px;
    /* Looks transparent, but is just solid enough to catch a click anywhere. */
    background: var(--see-through);
    color: var(--text);
    font-family: var(--font-ui);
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
    gap: 0.25em;
    max-width: 100%;
    font-size: clamp(12px, min(8.5cqw, calc(100cqh / (var(--rows) * 2.7))), 60px);
  }
  /* One alert: dark panel, red stripe, the driver's name in team colour. */
  .row {
    box-sizing: border-box;
    max-width: 100%;
    padding: 0.2em 0.6em 0.25em 0.55em;
    border-left: 0.28em solid var(--f1-red);
    border-radius: var(--corner);
    background: var(--panel);
    line-height: 1.1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row span {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .label {
    font-size: max(11px, 0.42em);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--alert-yellow);
  }
  /* In a small window the line may be longer than the window in some languages. */
  @container (max-width: 300px) {
    .label {
      white-space: normal;
    }
  }
  .first {
    font-size: max(11px, 0.5em);
    font-weight: 400;
    color: var(--text);
  }
  .last {
    font-family: var(--font-display);
    font-weight: 700;
    text-transform: uppercase;
    color: var(--team);
  }
  /* A new alert flashes red for 2.5 seconds, then settles into the dark panel. */
  .flash {
    animation: alert 0.5s linear 5;
  }
  .flash .label,
  .flash .first,
  .flash .last {
    animation: alert-text 0.5s linear 5;
  }
  /* Reduce motion: no flashing, but the same red with a white edge for as long as it shows. */
  @media (prefers-reduced-motion: reduce) {
    .flash {
      animation: none;
      background: var(--f1-red);
      box-shadow: inset 0 0 0 0.08em var(--text);
    }
    .flash .label,
    .flash .first,
    .flash .last {
      animation: none;
      color: var(--text);
    }
  }
  @keyframes alert {
    0%,
    49.9% {
      background: var(--f1-red);
      box-shadow: inset 0 0 0 0.08em var(--text);
    }
    50%,
    100% {
      background: var(--panel);
      box-shadow: none;
    }
  }
  @keyframes alert-text {
    0%,
    49.9% {
      color: var(--text);
    }
  }
</style>
