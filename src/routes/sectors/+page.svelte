<script lang="ts">
  import { onMount } from "svelte";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live } from "$lib/live.svelte";
  import { resizeGrip } from "$lib/resize";
  import { buildRows } from "$lib/sectors";
  import { settings } from "$lib/settings.svelte";
  import { trackTone } from "$lib/tone";
  import "$lib/overlay.css";

  onMount(() => {
    const stopLive = live.start();
    const stopSettings = settings.start();
    return () => {
      stopLive();
      stopSettings();
    };
  });

  const connected = $derived(live.connection?.kind === "connected" && !!live.snapshot);
  const rows = $derived(buildRows(connected ? live.sectors : null, settings.value.sectorCount));

  const banner = $derived.by(() => {
    if (connected && live.snapshot) return i18n.t(`track.${live.snapshot.track}`);
    if (live.connection?.kind === "waitingForSession") return i18n.t("status.noSession");
    if (live.connection?.kind === "disconnected") return i18n.t("status.waiting");
    return i18n.t("status.connecting");
  });
  const bannerTone = $derived(
    connected && live.snapshot ? trackTone(live.snapshot.track) : "neutral",
  );
</script>

<main class="panel" data-tauri-drag-region>
  <div class="inner" style="--rows: {rows.length}; --chars: {Math.max(banner.length, 6)}">
    <div class="banner tone-{bannerTone}">{banner}</div>
    <ul>
      {#each rows as row (row.sector)}
        <li>
          <span class="name">{i18n.t("sectors.sector", { n: row.sector })}</span>
          <span class="pill {connected ? row.flag : 'unknown'}">
            {connected ? i18n.t(`sectors.${row.flag}`) : "–"}
          </span>
        </li>
      {/each}
    </ul>
  </div>
  <div class="grip" use:resizeGrip={{ width: 150, height: 260 }} aria-hidden="true"></div>
</main>

<style>
  /* Everything scales with the window: one row = --u tall. */
  .panel {
    position: relative;
    box-sizing: border-box;
    height: 100vh;
    container-type: size;
    border-radius: 14px;
    background: rgba(10, 10, 12, 0.88);
    color: #fff;
    cursor: grab;
    overflow: hidden;
  }
  .panel > * {
    pointer-events: none;
  }
  .inner {
    --u: calc(100cqh / (var(--rows) + 2.7));
    box-sizing: border-box;
    height: 100%;
    padding: calc(var(--u) * 0.3) calc(var(--u) * 0.35);
    display: flex;
    flex-direction: column;
    gap: calc(var(--u) * 0.2);
  }
  .banner {
    flex: none;
    height: calc(var(--u) * 1.5);
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: calc(var(--u) * 0.6);
    background: #3a3a42;
    font-weight: 800;
    text-transform: uppercase;
    white-space: nowrap;
    /* As large as the height allows, but never wider than the banner. */
    font-size: min(calc(var(--u) * 0.72), calc(86cqw / (var(--chars) * 0.64)));
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }
  li {
    height: calc(var(--u) * 0.82);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: calc(var(--u) * 0.3);
    font-size: min(calc(var(--u) * 0.45), 6.4cqw);
  }
  .name {
    font-weight: 800;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .pill {
    flex: none;
    width: 52%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: calc(var(--u) * 0.2);
    font-weight: 800;
    text-transform: uppercase;
    white-space: nowrap;
    overflow: hidden;
    font-size: 0.92em;
  }
  .pill.clear {
    background: #4aab33;
  }
  .pill.yellow {
    background: #f5c800;
    color: #1a1a1a;
  }
  .pill.doubleYellow {
    background: repeating-linear-gradient(135deg, #f5c800 0 0.5em, #e69a00 0.5em 1em);
    color: #1a1a1a;
    font-size: 0.8em;
  }
  .pill.unknown {
    background: #3a3a42;
    color: #9a9aa4;
  }

  .tone-green {
    background: #2f9e44;
  }
  .tone-yellow {
    background: #f5c800;
    color: #1a1a1a;
  }
  .tone-orange {
    background: #e07b00;
  }
  .tone-red {
    background: #c1281d;
  }

  .grip {
    pointer-events: auto !important;
    position: absolute;
    right: 0;
    bottom: 0;
    width: 22px;
    height: 22px;
    cursor: nwse-resize;
    opacity: 0;
    background: linear-gradient(
      135deg,
      transparent 55%,
      rgba(255, 255, 255, 0.8) 55%,
      rgba(255, 255, 255, 0.8) 65%,
      transparent 65%,
      transparent 75%,
      rgba(255, 255, 255, 0.8) 75%,
      rgba(255, 255, 255, 0.8) 85%,
      transparent 85%
    );
  }
  .panel:hover .grip {
    opacity: 1;
  }
</style>
