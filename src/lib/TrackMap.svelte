<script lang="ts">
  // The circuit with the flags on it, and the cars if the user wants them (trackMap.ts).
  import type { Field } from "./race";
  import type { MapDrivers, SectorRow } from "./sectors";
  import { CarsOnMap, glideMs, inkOn, layoutTrack, numberText, plateSize, type CarPositions, type TrackShape } from "./trackMap";

  let {
    shape,
    turned,
    rows,
    width,
    height,
    text,
    positions,
    field,
    drivers,
    mine,
  }: {
    shape: TrackShape;
    /** Degrees clockwise; 0 = north at the top. */
    turned: number;
    rows: SectorRow[];
    width: number;
    height: number;
    /** Size of the numbers and names in px. */
    text: number;
    positions: CarPositions | null;
    field: Field | null;
    drivers: MapDrivers;
    /** Racing numbers of "my drivers". */
    mine: string[];
  } = $props();

  const layout = $derived(layoutTrack(shape, turned, rows, width, height, text));
  const memory = new CarsOnMap();
  const cars = $derived(positions && field ? memory.update(layout, positions, field, drivers, mine) : []);

  // Glide to a new measurement, but do not when only the window changed size or the map was turned.
  let glide = $state(0);
  let last: number | null = null;
  $effect.pre(() => {
    void [width, height, turned];
    glide = 0;
  });
  $effect.pre(() => {
    const at = positions?.at ?? null;
    glide = at === null ? 0 : glideMs(last, at);
    last = at;
  });

  const move = (x: number, y: number) => `transform: translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`;
</script>

<svg {width} {height} style="--glide: {glide}ms; font-size: {text}px" aria-hidden="true">
  <path class="edge" d={layout.outline} stroke-width={layout.track + 5} />
  <path class="road" d={layout.outline} stroke-width={layout.track} />
  {#each layout.sectors as s (s.sector)}
    {#if s.flag !== "clear"}
      <path class="flag" data-sector={s.sector} data-flag={s.flag} d={s.path} stroke-width={layout.track + 5} />
      {#if s.flag === "doubleYellow"}
        <path class="double" d={s.path} stroke-width={layout.track * 0.3} />
      {:else if s.flag === "slippery"}
        <path class="slippery" d={s.path} stroke-width={layout.track + 5} stroke-dasharray={layout.track * 0.5} />
      {/if}
    {/if}
  {/each}
  <path class="tick" d={layout.ticks} />
  <path class="finish" d={layout.finish} />
  {#each layout.sectors as s (s.sector)}
    {#if s.label}
      {#if s.flag !== "clear"}
        <rect class="plate" x={s.label.x - text * 0.95} y={s.label.y - text * 0.8} width={text * 1.9} height={text * 1.6} rx="2" />
      {/if}
      <text class={["num", { on: s.flag !== "clear" }]} x={s.label.x} y={s.label.y}>{s.sector}</text>
    {/if}
  {/each}
  <g class="compass" style="transform: translate({layout.compass.x}px, {layout.compass.y}px); font-size: {layout.compass.radius * 0.95}px">
    <circle r={layout.compass.radius} />
    <g transform="rotate({turned}) scale({layout.compass.radius})">
      <path class="north" d="M0,-0.8L0.32,0H-0.32Z" />
      <path class="south" d="M0,0.8L0.32,0H-0.32Z" />
    </g>
    <text x={layout.compass.letter.x} y={layout.compass.letter.y}>N</text>
  </g>
  {#each cars as car (car.number)}
    <g class={["car", { pit: car.inPit }]} data-car={car.tla} style={move(car.x, car.y)}>
      {#if car.label}
        <line class="leader" x2={car.label.x} y2={car.label.y} />
      {/if}
      {#if car.numbered}
        {const plate = $derived(plateSize(car.number, numberText(text)))}
        <rect class={["plate-car", { marked: car.marked }]} x={-plate.w} y={-plate.h} width={plate.w * 2} height={plate.h * 2} rx={plate.h * 0.6} style:fill={car.colour || null} />
        <text class="number {inkOn(car.colour)}">{car.number}</text>
      {:else}
        <circle class={{ marked: car.marked }} r={layout.track * (car.marked ? 0.95 : 0.6)} style:fill={car.colour || null} />
      {/if}
      {#if car.label}
        <g class="name" style={move(car.label.x, car.label.y)}>
          <rect x={-text * 1.5} y={-text * 0.75} width={text * 3} height={text * 1.5} rx="2" style:fill={car.colour || null} />
          <text class={inkOn(car.colour)}>{car.tla}</text>
        </g>
      {/if}
    </g>
  {/each}
</svg>

<style>
  svg {
    display: block;
    overflow: hidden;
    font-family: var(--font-ui);
    font-weight: 700;
  }
  path {
    fill: none;
    stroke-linejoin: round;
  }
  .edge {
    stroke: var(--ink);
  }
  .road {
    stroke: #6b6d84;
  }
  .flag {
    stroke: var(--flag-yellow);
  }
  /* Two yellow flags: a dark line through the middle. */
  .double {
    stroke: var(--ink);
  }
  /* The FIA flag for a slippery surface: yellow with red stripes. */
  .slippery {
    stroke: var(--flag-red);
  }
  .tick {
    stroke: var(--panel);
    stroke-width: 2;
  }
  .finish {
    stroke: var(--text);
    stroke-width: 3;
  }
  text {
    text-anchor: middle;
    dominant-baseline: central;
  }
  .num {
    font-size: var(--size-label);
    fill: var(--text-muted);
  }
  .num.on {
    font-size: 1em;
    fill: var(--ink);
  }
  .plate {
    fill: var(--flag-yellow);
  }
  .compass circle {
    fill: var(--panel-raised);
    stroke: var(--text-muted);
    stroke-width: 1;
  }
  .compass .north {
    fill: var(--f1-red);
  }
  .compass .south {
    fill: var(--text-muted);
  }
  .compass text {
    fill: var(--text);
  }
  .car,
  .name {
    transition: transform var(--glide) linear;
  }
  .car circle,
  .plate-car,
  .name rect {
    fill: var(--text-muted);
  }
  .car circle,
  .plate-car {
    stroke: var(--ink);
    stroke-width: 1.5;
  }
  .car .marked {
    stroke: var(--text);
    stroke-width: 2;
  }
  .pit {
    opacity: 0.55;
  }
  .leader {
    stroke: var(--text);
    stroke-width: 1.5;
  }
  .number {
    letter-spacing: -0.06em;
  }
  .number,
  .name text {
    font-size: var(--size-small);
  }
  .car .dark {
    fill: var(--ink);
  }
  .car .light {
    fill: var(--text);
  }
</style>
