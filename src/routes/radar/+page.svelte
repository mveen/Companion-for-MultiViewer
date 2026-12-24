<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount, untrack } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import type { OverlayVisibility } from "../../lib/coreTypes";
  import { formatClock } from "../../lib/i18n/format";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import { createPlacing } from "../../lib/placing.svelte";
  import PlacementFrame from "../../lib/PlacementFrame.svelte";
  import { createBasemap, type Basemap } from "../../lib/radar/basemap";
  import { browserDeps, type RadarImage } from "../../lib/radar/browser";
  import { chosenCircuit } from "../../lib/radar/circuits";
  import { createFeed, frameKey, type FeedState } from "../../lib/radar/feed";
  import { ageMinutes, formatOffset, holdMs, imageZoom, latestObserved, offsetMinutes, STALE_MINUTES, type Frame } from "../../lib/radar/frames";
  import { mapZoomFor, placeAt, placeImage, radiusPx, ringsFor } from "../../lib/radar/geo";
  import { createOutlookFeed, type OutlookState } from "../../lib/radar/outlookFeed";
  import OutlookStrip from "../../lib/radar/OutlookStrip.svelte";
  import { LEVELS } from "../../lib/radar/palette";
  import { settings } from "../../lib/settings.svelte";
  import { followsWindow, TEXT_SIZE_DEFAULT } from "../../lib/textSize";
  import { minSize } from "../../lib/windows";
  import "../../lib/overlay.css";

  const place = createPlacing("radar");
  const MIN = minSize("radar");
  /** Below this window height the outlook shrinks to its summary, to keep the map. */
  const COMPACT_BELOW = 430;

  let open = $state(false);
  let width = $state(0);
  let height = $state(0);
  let radar = $state.raw<FeedState<RadarImage>>({ frames: [], zoom: null, images: new Map(), problem: null });
  let outlook = $state.raw<OutlookState>({ outlook: null, fetchedAt: null, failed: false });
  let windowHeight = $state(0);
  let windowWidth = $state(0);
  // The map always fills the window. The text around it either keeps the fixed
  // size (14 px = as designed) or grows with the window (480 × 600 = as designed).
  const textZoom = $derived(
    followsWindow(settings.value.textFollowsWindow, "radar")
      ? Math.min(3, Math.max(0.6, Math.min(windowWidth / 480, windowHeight / 600) || 1))
      : settings.value.textSize / TEXT_SIZE_DEFAULT,
  );
  let index = $state(0);
  let now = $state(Date.now());
  let mapFailed = $state(false);
  let mapBox = $state<HTMLDivElement>();
  let canvas = $state<HTMLCanvasElement>();
  let basemap: Basemap | null = null;
  let mapRequested = false;
  /** Raised to try again after the map library itself did not load. */
  let mapAttempt = $state(0);
  const MAP_RETRY_MS = 60_000;

  const feed = createFeed(browserDeps, (next) => (radar = next));
  const forecast = createOutlookFeed(
    { fetchJson: browserDeps.fetchJson, schedule: browserDeps.schedule, now: () => Date.now() },
    (next) => {
      now = Date.now();
      outlook = next;
    },
  );

  const circuit = $derived(chosenCircuit(settings.value.radarCircuit, live.circuit));
  const range = $derived(settings.value.radarRangeKm);
  const zoom = $derived(circuit && width > 0 && height > 0 ? mapZoomFor(circuit.lat, range, width, height) : null);
  const placed = $derived(zoom === null ? null : placeImage(zoom, width, height));
  const rings = $derived(
    circuit && zoom !== null ? ringsFor(range).map((km) => ({ km, r: radiusPx(circuit.lat, km, zoom) })) : [],
  );

  // Only frames whose image has arrived take part in the animation.
  const frames = $derived(radar.frames.filter((f) => radar.images.has(frameKey(f, radar.frames))));
  const frame = $derived(frames[Math.min(index, frames.length - 1)]);
  const image = $derived(frame ? radar.images.get(frameKey(frame, radar.frames)) : undefined);
  const newest = $derived(radar.frames[latestObserved(radar.frames)]);
  const age = $derived(newest ? ageMinutes(newest.time, now) : null);
  const stale = $derived(age !== null && age > STALE_MINUTES);
  const dry = $derived(frames.length > 0 && [...radar.images.values()].every((i) => i.wet === 0));

  const clock = (time: number) =>
    formatClock(time * 1000, i18n.locale);
  const axisLabel = (f: Frame | undefined) => (f ? formatOffset(offsetMinutes(f, radar.frames), i18n.t("radar.now")) : "");
  const firstLabel = $derived(axisLabel(radar.frames[0]));
  const lastLabel = $derived(axisLabel(radar.frames[radar.frames.length - 1]));
  const playing = $derived(frame ? radar.frames.indexOf(frame) : -1);
  const label = $derived.by(() => {
    if (!frame) return "";
    const minutes = offsetMinutes(frame, radar.frames);
    if (frame.forecast) return i18n.t(mixed ? "radar.estimateAhead" : "radar.forecast", { n: minutes, time: clock(frame.time) });
    if (minutes === 0) return i18n.t("radar.latest", { time: clock(frame.time) });
    return i18n.t("radar.past", { n: -minutes, time: clock(frame.time) });
  });

  // True while the past on screen really is RainViewer's radar.
  const mixed = $derived(radar.frames.some((f) => f.real));

  const message = $derived.by(() => {
    if (!circuit) return i18n.t(settings.value.radarCircuit === "auto" ? "radar.noSession" : "radar.unknownCircuit");
    if (frames.length === 0) return i18n.t(radar.problem ? "radar.unavailable" : "radar.loading");
    return "";
  });

  // Ask for images only while the window is open; wait a moment while resizing.
  $effect(() => {
    if (!open || !circuit || !placed) {
      feed.setTarget(null);
      return;
    }
    const target = { lat: circuit.lat, lon: circuit.lon, zoom: placed.zoom, realPast: circuit.realPast };
    const timer = setTimeout(() => feed.setTarget(target), 250);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const target = open ? circuit : null;
    untrack(() => forecast.setTarget(target));
  });

  // A change of circuit must never show the previous circuit's rain.
  $effect(() => {
    void circuit?.key;
    untrack(() => feed.setTarget(null));
  });

  $effect(() => {
    if (!open || !circuit || zoom === null || !mapBox) return;
    void mapAttempt;
    const view = { lat: circuit.lat, lon: circuit.lon, zoom };
    if (basemap) basemap.show(view.lat, view.lon, view.zoom);
    else if (!mapRequested) {
      mapRequested = true;
      createBasemap(mapBox, view, (failed) => (mapFailed = failed))
        .then((map) => {
          basemap = map;
          // The window may have changed while the map library was loading.
          if (circuit && zoom !== null) map.show(circuit.lat, circuit.lon, zoom);
        })
        .catch(() => {
          mapFailed = true;
          mapRequested = false;
        });
    }
  });

  // A failed map is tried again while the window is open.
  $effect(() => {
    if (!open || !mapFailed) return;
    const timer = setInterval(() => {
      if (basemap) basemap.retry();
      else mapAttempt += 1;
    }, MAP_RETRY_MS);
    return () => clearInterval(timer);
  });

  // Animation: stands still while the window is closed. With "Reduce motion" on it stays at the
  // newest measurement; the outlook below the map tells what is coming.
  $effect(() => {
    if (prefersReducedMotion.current) {
      index = Math.max(0, latestObserved(frames));
      return;
    }
    if (!open || frames.length < 2) return;
    const current = Math.min(index, frames.length - 1);
    const timer = setTimeout(() => (index = (current + 1) % frames.length), holdMs(current, frames));
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (!canvas || width === 0) return;
    const ratio = window.devicePixelRatio || 1;
    canvas.width = Math.round(width * ratio);
    canvas.height = Math.round(height * ratio);
    const context = canvas.getContext("2d");
    if (!context || !frame || !image || zoom === null || radar.zoom === null) return;
    const at = placeAt(zoom, imageZoom(frame, radar.zoom), width, height);
    context.scale(ratio, ratio);
    context.imageSmoothingEnabled = true;
    context.drawImage(image.canvas, at.left, at.top, at.size, at.size);
  });

  onMount(() => {
    const stopPlacing = place.start();
    const stopLive = live.start();
    const stopSettings = settings.start();
    let alive = true;
    let unlisten: (() => void) | undefined;
    void listen<OverlayVisibility>("overlay-visibility", (e) => {
      if (e.payload.label === "radar") open = e.payload.visible;
    }).then((fn) => {
      if (alive) unlisten = fn;
      else fn();
    });
    void invoke<Record<string, boolean>>("overlay_visibility")
      .then((v) => (open = v.radar === true))
      .catch(() => {});
    const tick = setInterval(() => (now = Date.now()), 30_000);
    return () => {
      alive = false;
      unlisten?.();
      clearInterval(tick);
      feed.setTarget(null);
      forecast.setTarget(null);
      basemap?.remove();
      stopPlacing();
      stopLive();
      stopSettings();
    };
  });
</script>

<svelte:window bind:innerHeight={windowHeight} bind:innerWidth={windowWidth} />

<main class="panel" data-tauri-drag-region style="--text-zoom: {textZoom}">
  <header>
    <span class="circuit">{circuit?.name ?? i18n.t("window.radar")}</span>
    {#if circuit}
      <span class="badge {circuit.kind}">{i18n.t(mixed ? "radar.mixed" : `radar.${circuit.kind}`)}</span>
    {/if}
  </header>

  <div class="view" bind:clientWidth={width} bind:clientHeight={height}>
    <div class="map" bind:this={mapBox}></div>
    <canvas bind:this={canvas}></canvas>
    {#if circuit}
      <svg {width} {height} aria-hidden="true">
        <g transform="translate({width / 2} {height / 2})">
          {#each rings as ring (ring.km)}
            <circle r={ring.r} />
            <!-- Upper right: clear of the time label (top left) and the notes (bottom). -->
            <text x={ring.r * Math.SQRT1_2} y={-ring.r * Math.SQRT1_2 + 4}>{ring.km} km</text>
          {/each}
          <circle class="spot" r="5" />
        </g>
      </svg>
    {/if}
    {#if frame && !message}
      <div class="time" class:ahead={frame.forecast}>{label}</div>
    {/if}
    <div class="notes">
      {#if stale}<div class="note warn">{i18n.t("radar.stale", { n: age ?? 0 })}</div>
      {:else if radar.problem === "list" && frames.length > 0}<div class="note warn">{i18n.t("radar.unavailable")}</div>
      {:else if radar.problem === "images" && frames.length > 0}<div class="note">{i18n.t("radar.gaps")}</div>{/if}
      {#if mapFailed}<div class="note">{i18n.t("radar.noMap")}</div>{/if}
      {#if dry && !message}<div class="note">{i18n.t("radar.dry")}</div>{/if}
    </div>
    {#if message}<div class="message">{message}</div>{/if}
  </div>

  {#if circuit}
    <OutlookStrip data={outlook} {circuit} {now} compact={windowHeight > 0 && windowHeight / textZoom < COMPACT_BELOW} />
  {/if}

  <footer>
    {#if circuit?.kind === "estimate"}
      <div class="estimate-note">{i18n.t(mixed ? "radar.mixedNote" : "radar.estimateNote")}</div>
    {/if}
    <div class="timeline">
      {#each radar.frames as f, i (f.path)}
        <i
          class:ahead={f.forecast}
          class:now={f === newest}
          class:on={f === frame}
          class:passed={i <= playing}
          class:ready={radar.images.has(frameKey(f, radar.frames))}
        ></i>
      {/each}
    </div>
    <div class="axis">
      <span>{firstLabel}</span>
      <span>{lastLabel}</span>
    </div>
    <div class="legend">
      <span>{i18n.t("radar.light")}</span>
      {#each LEVELS as level (level.from)}
        <b style="background: rgb({level.rgba.slice(0, 3).join(' ')})"></b>
      {/each}
      <span>{i18n.t("radar.heavy")}</span>
      <span class="live">{i18n.t("radar.liveNote")}</span>
    </div>
    <div class="credit">
      {mixed ? "RainViewer · " : ""}LibreWXR{circuit ? ` · ${circuit.source}` : ""} · Open-Meteo (CC BY 4.0) · © OpenStreetMap ·
      OpenFreeMap
    </div>
  </footer>

  {#if place.placing}
    <PlacementFrame name={i18n.t("window.radar")} min={MIN} onfinish={place.finish} />
  {/if}
</main>

<style>
  .panel {
    position: relative;
    box-sizing: border-box;
    height: 100vh;
    display: flex;
    flex-direction: column;
    border-radius: 0;
    background: var(--panel);
    color: var(--text);
    font-family: var(--font-ui);
    cursor: grab;
    overflow: hidden;
  }
  /* Everything passes presses on to the panel: a click unlocks, holding drags. */
  .panel > header,
  .panel > .view,
  .panel > :global(.outlook),
  .panel > footer {
    pointer-events: none;
  }
  /* The text parts scale together (see textZoom); the map does not. */
  header,
  footer,
  .time,
  .notes,
  .message,
  .panel > :global(.outlook) {
    zoom: var(--text-zoom, 1);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 10px 8px 12px;
    background: var(--panel-raised);
    border-left: 3px solid var(--f1-red);
  }
  .circuit {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-family: var(--font-display);
    font-size: 13px;
    font-weight: 700;
    text-transform: uppercase;
  }
  .badge {
    flex: none;
    padding: 3px 8px;
    border-radius: var(--corner);
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
  }
  .badge.radar {
    background: var(--flag-green);
    color: var(--ink);
  }
  .badge.estimate {
    background: var(--message-blue);
  }
  .view {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    background: #10131c;
  }
  .map,
  canvas,
  svg {
    position: absolute;
    inset: 0;
  }
  .view .map {
    position: absolute;
    width: 100%;
    height: 100%;
    /* The stock dark style is barely readable as a small overlay on top of video. */
    filter: brightness(1.7);
  }
  canvas {
    width: 100%;
    height: 100%;
  }
  circle {
    fill: none;
    stroke: rgba(255, 255, 255, 0.4);
    stroke-width: 1;
  }
  circle.spot {
    fill: var(--text);
    stroke: var(--f1-red);
    stroke-width: 3;
  }
  text {
    fill: rgba(255, 255, 255, 0.75);
    stroke: var(--shade);
    stroke-width: 3;
    paint-order: stroke;
    font-size: 11px;
    text-anchor: middle;
  }
  .time {
    position: absolute;
    top: 8px;
    left: 8px;
    padding: 4px 9px;
    border-radius: var(--corner);
    background: var(--f1-red);
    font-size: 12px;
    font-weight: 700;
    text-transform: uppercase;
    font-variant-numeric: tabular-nums;
  }
  .time.ahead {
    background: var(--rain-purple);
  }
  .notes {
    position: absolute;
    right: 8px;
    bottom: 8px;
    left: 8px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
  }
  .note {
    padding: 3px 8px;
    border-radius: var(--corner);
    background: rgba(27, 28, 39, 0.9);
    font-size: 11px;
  }
  .note.warn {
    color: var(--alert-yellow);
  }
  .message {
    position: absolute;
    top: 62%;
    left: 50%;
    transform: translateX(-50%);
    width: max-content;
    max-width: 85%;
    padding: 8px 12px;
    border-radius: var(--corner);
    background: rgba(27, 28, 39, 0.92);
    font-size: 12px;
    text-align: center;
  }
  footer {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 7px 10px;
  }
  .estimate-note {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 11px;
    color: var(--alert-yellow);
  }
  /* One continuous bar from the oldest to the newest step; red is what has played. */
  .timeline {
    display: flex;
    align-items: center;
    height: 12px;
  }
  .timeline i {
    flex: 1;
    height: 4px;
    background: #24243a;
  }
  .timeline i.ready {
    background: var(--hairline);
  }
  .timeline i.ready.passed {
    background: var(--f1-red);
  }
  .timeline i.now {
    box-shadow: 2px 0 0 0 var(--text);
  }
  /* The frame on screen: a thin white marker at its right edge. */
  .timeline i.on {
    position: relative;
  }
  .timeline i.on::after {
    content: "";
    position: absolute;
    top: -4px;
    right: -1px;
    bottom: -4px;
    width: 3px;
    background: var(--text);
  }
  .axis {
    display: flex;
    justify-content: space-between;
    margin-top: 2px;
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .legend {
    display: flex;
    align-items: center;
    gap: 3px;
    font-size: 11px;
    text-transform: uppercase;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
  }
  .legend b {
    width: 12px;
    height: 7px;
  }
  .legend .live {
    min-width: 0;
    margin-left: auto;
    padding-left: 8px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* Credits are a licence condition: they wrap in a small window, never get cut off. */
  .credit {
    line-height: 1.25;
    font-size: 11px;
    color: var(--text-muted);
  }
</style>
