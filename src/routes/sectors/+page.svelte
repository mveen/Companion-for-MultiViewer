<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { emit, listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import type { OverlayVisibility } from "../../lib/coreTypes";
  import { listenAll } from "../../lib/events";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import { createPlacing } from "../../lib/placing.svelte";
  import PlacementFrame from "../../lib/PlacementFrame.svelte";
  import { buildRows, fixedLayoutFor, formatRemaining, layoutFor, PAD } from "../../lib/sectors";
  import { settings } from "../../lib/settings.svelte";
  import { followsWindow } from "../../lib/textSize";
  import { trackTone } from "../../lib/tone";
  import TrackMap from "../../lib/TrackMap.svelte";
  import { MAP_MIN, unplacedFlags } from "../../lib/trackMap";
  import { minSize } from "../../lib/windows";
  import "../../lib/overlay.css";

  const place = createPlacing("sectors");
  const MIN = minSize("sectors");

  onMount(() => {
    const stopPlacing = place.start();
    const stopLive = live.start();
    const stopSettings = settings.start();
    let alive = true;
    let unlisten: (() => void) | undefined;
    void listen<OverlayVisibility>("overlay-visibility", (e) => {
      if (e.payload.label === "sectors") open = e.payload.visible;
    }).then((fn) => {
      if (alive) unlisten = fn;
      else fn();
    });
    const stopAsking = listenAll({ "sectors-room-ask": tellRoom });
    void invoke<Record<string, boolean>>("overlay_visibility")
      .then((v) => (open = v.sectors === true))
      .catch(() => {});
    return () => {
      alive = false;
      unlisten?.();
      stopAsking();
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
  let width = $state(300);
  let height = $state(130);
  // Either the cells grow with the window, or the numbers keep the app's text size.
  const follows = $derived(followsWindow(settings.value.textFollowsWindow, "sectors"));
  const layout = $derived(
    follows
      ? layoutFor(rows.length, width, height)
      : fixedLayoutFor(rows.length, width, settings.value.textSize),
  );
  // The circuit, if the user chose it, its shape is known and there is room for it.
  const mapHeight = $derived(height - layout.head - PAD);
  const wantedShape = $derived(settings.value.sectorsView === "circuit" && connected && rows.length > 0 ? live.trackShape : null);
  const hasRoom = $derived(width >= MAP_MIN.width && mapHeight >= MAP_MIN.height);
  const shape = $derived(hasRoom ? wantedShape : null);
  // The settings say why there are blocks although the user chose the circuit.
  const tooSmall = $derived(wantedShape !== null && !hasRoom);
  const tellRoom = () => void emit("sectors-room", { tooSmall }).catch(() => {});
  $effect(tellRoom);
  // Flags in sectors whose place is unknown: their numbers go in the header.
  const elsewhere = $derived(shape ? unplacedFlags(shape, rows) : []);
  const mapText = $derived(follows ? Math.max(11, Math.min(width / 42, mapHeight / 26)) : settings.value.textSize);
  // The core only asks MultiViewer where the cars are while this window shows them.
  let open = $state(false);
  const wantsCars = $derived(open && shape !== null && settings.value.sectorsDrivers !== "none");
  $effect(() => {
    void invoke("set_car_positions", { wanted: wantsCars }).catch(() => {});
  });
  const slippery = $derived(connected && rows.some((row) => row.flag === "slippery"));
  const bannerTone = $derived(
    connected && live.snapshot ? trackTone(live.snapshot.track) : "neutral",
  );
</script>

<main
  class="panel"
  data-tauri-drag-region
  bind:clientWidth={width}
  bind:clientHeight={height}
  style="--cols: {layout.cols}; --cell: {layout.cell}px; --head: {layout.head}px"
>
  <header>
    <span class="chip tone-{bannerTone}">{banner}</span>
    {#if live.stalled}<span class="where">{i18n.t("panel.stalled")}</span>{/if}
    {#if elsewhere.length > 0}
      <span class="where">{i18n.t("sectors.sector", { n: elsewhere.join(", ") })}</span>
    {/if}
    {#if slippery}
      <span class="slip"><i></i><span class="slip-text">{i18n.t("sectors.slippery")}</span></span>
    {/if}
    {#if time}<span class="time">{time}</span>{/if}
  </header>
  {#if connected && rows.length === 0}
    <p class="empty">{i18n.t("sectors.waiting")}</p>
  {:else if shape}
    <div class="map">
      <TrackMap
        {shape}
        turned={settings.value.sectorsTurn[shape.key] ?? 0}
        {rows}
        {width}
        height={mapHeight}
        text={mapText}
        positions={live.positions}
        field={live.field}
        drivers={settings.value.sectorsDrivers}
        mine={live.clicked ? [...settings.value.drivers, live.clicked] : settings.value.drivers}
      />
    </div>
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
  /* Everything scales with the window: layoutFor picks one or two rows and the cell size. */
  .panel {
    --pad: 6px;
    --gap: 3px;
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
  .where {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--flag-yellow);
  }
  /* Gives way before the track status does. */
  .slip {
    flex: 0 1000 auto;
    min-width: 1em;
    display: flex;
    align-items: center;
    gap: 0.4em;
    font-size: var(--size-small);
  }
  .slip i {
    flex: none;
    width: 1em;
    height: 1em;
    background: repeating-linear-gradient(90deg, var(--flag-yellow) 0 0.2em, var(--flag-red) 0.2em 0.4em);
  }
  .slip-text {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* Under this width there is no room for more than the text the window gives. */
  @container (min-width: 241px) {
    header {
      font-size: max(11px, calc(var(--head) * 0.4));
    }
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
  .map {
    margin: 0 calc(-1 * var(--pad));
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
    color: var(--text);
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
    background: var(--flag-yellow);
    color: var(--ink);
  }
  .chip.tone-red {
    background: var(--flag-red);
    color: var(--text);
  }
</style>
