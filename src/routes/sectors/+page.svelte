<script lang="ts">
  import { onMount } from "svelte";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live } from "$lib/live.svelte";
  import { createPlacing } from "$lib/placing.svelte";
  import PlacementFrame from "$lib/PlacementFrame.svelte";
  import { buildRows } from "$lib/sectors";
  import { settings } from "$lib/settings.svelte";
  import { trackTone } from "$lib/tone";
  import "$lib/overlay.css";

  const place = createPlacing("sectors");
  const MIN = { width: 150, height: 260 };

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

  const connected = $derived(live.connection?.kind === "connected" && !!live.snapshot);
  const rows = $derived(buildRows(connected ? live.sectors : null));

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
    {#if connected && rows.length === 0}
      <p class="empty">{i18n.t("sectors.waiting")}</p>
    {/if}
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
  {#if place.placing}
    <PlacementFrame name={i18n.t("window.sectors")} min={MIN} onfinish={place.finish} />
  {/if}
</main>

<style>
  /* Everything scales with the window: one row = --u tall. */
  .panel {
    /* One green for both the banner and the "clear" pills. */
    --clear-green: #2f9e44;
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
  .empty {
    margin: auto 0;
    text-align: center;
    color: #9a9aa4;
    font-size: min(calc(var(--u) * 0.5), 6cqw);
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
    background: var(--clear-green);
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
    background: var(--clear-green);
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
</style>
