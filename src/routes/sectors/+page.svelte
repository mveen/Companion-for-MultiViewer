<script lang="ts">
  import { onMount } from "svelte";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live } from "$lib/live.svelte";
  import { createPlacing } from "$lib/placing.svelte";
  import PlacementFrame from "$lib/PlacementFrame.svelte";
  import { buildRows, columnsFor, formatRemaining } from "$lib/sectors";
  import { settings } from "$lib/settings.svelte";
  import { trackTone } from "$lib/tone";
  import "$lib/overlay.css";

  const place = createPlacing("sectors");
  const MIN = { width: 160, height: 90 };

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
  const time = $derived(connected ? formatRemaining(live.remaining) : "");
  const cols = $derived(columnsFor(rows.length));
  const slippery = $derived(connected && rows.some((row) => row.flag === "slippery"));
  const bannerTone = $derived(
    connected && live.snapshot ? trackTone(live.snapshot.track) : "neutral",
  );
</script>

<main class="panel" data-tauri-drag-region style="--cols: {cols}">
  <header>
    <span class="chip tone-{bannerTone}">{banner}</span>
    {#if slippery}
      <span class="slip"><i></i><span class="slip-text">{i18n.t("sectors.slippery")}</span></span>
    {/if}
    {#if time}<span class="time">{time}</span>{/if}
  </header>
  {#if connected && rows.length === 0}
    <p class="empty">{i18n.t("sectors.waiting")}</p>
  {:else}
    <ol>
      {#each rows as row (row.sector)}
        <li class={connected ? row.flag : "clear"} title={i18n.t(`sectors.${row.flag}`)}>
          <span class="num">{row.sector}</span>
        </li>
      {/each}
    </ol>
  {/if}
  {#if place.placing}
    <PlacementFrame name={i18n.t("window.sectors")} min={MIN} onfinish={place.finish} />
  {/if}
</main>

<style>
  /* Everything scales with the window: the cells are as large as width and height allow. */
  .panel {
    --pad: 6px;
    --gap: 3px;
    --head: clamp(24px, 8cqw, 40px);
    --cell-w: calc((100cqw - 2 * var(--pad) - (var(--cols) - 1) * var(--gap)) / var(--cols));
    --cell-h: calc((100cqh - var(--head) - 3 * var(--pad) - var(--gap)) / 2.4);
    --cell: max(8px, min(var(--cell-w), var(--cell-h)));
    position: relative;
    box-sizing: border-box;
    height: 100vh;
    container-type: size;
    padding: 0 var(--pad) var(--pad);
    background: var(--panel);
    color: var(--text);
    font-family: var(--font-ui);
    cursor: grab;
    overflow: hidden;
  }
  .panel > * {
    pointer-events: none;
  }
  header {
    height: var(--head);
    margin: 0 calc(-1 * var(--pad)) var(--pad);
    padding: 0 var(--pad);
    display: flex;
    align-items: center;
    gap: calc(var(--head) * 0.25);
    background: var(--panel-raised);
    border-left: 3px solid var(--f1-red);
    font-size: calc(var(--head) * 0.4);
    font-weight: 700;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .chip {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    padding: 0.18em 0.6em;
    border-radius: var(--corner);
    background: var(--panel);
    color: var(--text-muted);
  }
  .slip {
    flex: none;
    display: flex;
    align-items: center;
    gap: 0.4em;
    font-size: 0.85em;
  }
  .slip i {
    width: 1em;
    height: 1em;
    background: repeating-linear-gradient(90deg, var(--flag-yellow) 0 0.2em, var(--flag-red) 0.2em 0.4em);
  }
  /* In a narrow window only the striped flag square stays. */
  @container (max-width: 240px) {
    .slip-text {
      display: none;
    }
  }
  .time {
    flex: none;
    margin-left: auto;
    font-variant-numeric: tabular-nums;
  }
  .empty {
    margin: calc(var(--head) * 0.5) 0 0;
    text-align: center;
    color: var(--text-muted);
    font-size: calc(var(--head) * 0.4);
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(var(--cols), var(--cell));
    grid-auto-rows: calc(var(--cell) * 1.2);
    gap: var(--gap);
    justify-content: start;
    font-size: calc(var(--cell) * 0.42);
    font-weight: 700;
  }
  li {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--panel-raised);
    color: var(--text-muted);
    border-radius: var(--corner);
    font-variant-numeric: tabular-nums;
  }
  li.yellow,
  li.doubleYellow {
    background: var(--flag-yellow);
    color: var(--ink);
  }
  /* Two yellow flags: two thin dark lines under the number. */
  li.doubleYellow {
    padding-bottom: 0.5em;
  }
  li.doubleYellow::after {
    content: "";
    position: absolute;
    left: 18%;
    right: 18%;
    bottom: 14%;
    height: 0.34em;
    border-top: 0.12em solid var(--ink);
    border-bottom: 0.12em solid var(--ink);
  }
  /* The FIA flag for a slippery surface: yellow with red stripes. */
  li.slippery {
    background: repeating-linear-gradient(90deg, var(--flag-yellow) 0 18%, var(--flag-red) 18% 36%);
    color: #fff;
  }
  li.slippery .num {
    padding: 0.05em 0.2em;
    background: var(--ink);
    border-radius: var(--corner);
  }

  .chip.tone-green {
    background: var(--flag-green);
    color: var(--ink);
  }
  .chip.tone-yellow {
    background: var(--flag-yellow);
    color: var(--ink);
  }
  .chip.tone-orange {
    background: #ff9500;
    color: var(--ink);
  }
  .chip.tone-red {
    background: var(--flag-red);
    color: #fff;
  }
</style>
