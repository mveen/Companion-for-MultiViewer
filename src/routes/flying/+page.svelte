<script lang="ts">
  import { untrack } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import { slide } from "svelte/transition";
  import { driverName, driverRow } from "../../lib/driverName";
  import { buildFlying, estimated, type FlyingRow } from "../../lib/flying";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import LapBar from "../../lib/LapBar.svelte";
  import LapClock from "../../lib/LapClock.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { lapTime, signed } from "../../lib/quali";
  import { readableColour } from "../../lib/rcm";
  import { formatRemaining } from "../../lib/sectors";
  import Tyre from "../../lib/Tyre.svelte";
  import { waitingKey } from "../../lib/windowData";
  import { minSize } from "../../lib/windows";

  const MIN = minSize("flying");

  const connected = $derived(live.connection?.kind === "connected");
  // In practice the core sends the cars for the Potential window only.
  const quali = $derived(connected && live.quali?.practice !== true ? live.quali : null);
  const flying = $derived(quali && quali.part !== null ? buildFlying(quali) : null);

  const message = $derived.by(() => {
    const key = waitingKey(live.connection, live.field !== null);
    if (key) return i18n.t(key);
    if (!quali) return i18n.t("quali.only");
    if (!flying) return i18n.t("quali.noPart");
    return flying.rows.length === 0 ? i18n.t("flying.none") : "";
  });

  const title = $derived(flying?.part ? i18n.t("flying.title", { part: flying.part }) : i18n.t("window.flying"));
  const right = $derived.by(() => {
    const parts: string[] = [];
    const time = connected ? formatRemaining(live.remaining) : "";
    if (time) parts.push(time);
    if (flying?.through) parts.push(i18n.t("flying.top", { n: flying.through }));
    if (flying && flying.pole !== null) parts.push(`P1 ${lapTime(flying.pole)}`);
    return parts.join(" · ");
  });
  const outLap = $derived(flying && flying.outLap.length > 0 ? i18n.t("flying.outLap", { names: flying.outLap.map((c) => c.tla).join(" · ") }) : "");

  const compound = (row: FlyingRow) => live.field?.cars.find((c) => c.number === row.car.number)?.compound ?? "";

  const moving = (ms: number) => (prefersReducedMotion.current ? 0 : ms);

  /** Plays once each time the value becomes something else that is not empty; not when the row appears. */
  function onNew(value: () => string, frames: Keyframe[], duration: number) {
    return (node: HTMLElement) => {
      let last = untrack(value);
      $effect(() => {
        const now = value();
        if (now && now !== last && moving(1)) node.animate(frames, { duration, easing: "ease-out" });
        last = now;
      });
    };
  }
  const SWEEP: Keyframe[] = [
    { transform: "translateX(-100%)", opacity: 1 },
    { transform: "translateX(100%)", opacity: 1 },
  ];
  const POP: Keyframe[] = [{ scale: 1 }, { scale: 1.2 }, { scale: 1 }];

  /** A slower sector gets no light: only what is good news moves. */
  const goodSector = (row: FlyingRow, i: number) => {
    const { time, tone } = row.sectors[i];
    return time === null || tone === "slower" ? "" : String(time);
  };
  const isPole = (row: FlyingRow) => row.finished && row.place === 1;
</script>

<Panel label="flying" name={title} min={MIN} {right} scale={[25, 30]} hug>
  {#if message || !flying}
    <p class="empty">{message}</p>
  {:else}
    <ol>
      {#each flying.rows as row (row.car.number)}
        {const tyre = $derived(compound(row))}
        <li
          {...driverRow(row.car.number, row.car.colour)}
          style="--team: {readableColour(row.car.colour)}"
          transition:slide={{ duration: moving(400) }}
        >
          <div class="name">
            <span class="light best" {@attach onNew(() => (isPole(row) ? "pole" : ""), SWEEP, 900)}></span>
            <span class="position">{row.car.position}</span>
            <b {...driverName(row.car.number)}>{row.car.name}</b>
            {#if tyre}<Tyre compound={tyre} />{/if}
            <span class="lap">
              {#if row.finished}{row.time === null ? "–" : lapTime(row.time)}
              {:else if row.car.lapMs !== null}<LapClock lapMs={row.car.lapMs} paused={quali?.paused === true} />{/if}
            </span>
            <span
              class={["place", { expected: !row.finished, pole: isPole(row), good: row.good, bad: row.place !== null && !row.good }]}
              {@attach onNew(() => (row.finished ? "real" : row.place === null ? "" : "expected"), POP, 450)}
              >{#if !row.finished}<small>{i18n.t("flying.expected")}</small>{/if}<span>{row.place === null ? "P?" : `P${row.place}`}</span></span
            >
          </div>
          <div class="sectors">
            {#each row.sectors as sector, i (i)}
              <div class={["sector", { now: !row.finished && row.done === i, fastest: sector.tone === "best" }]}>
                <span class={["light", sector.tone]} {@attach onNew(() => goodSector(row, i), SWEEP, 800)}></span>
                <div class="times">
                  {#if sector.time !== null}
                    <b class={sector.tone}>{lapTime(sector.time)}</b>
                    {#if sector.diff !== null}<small class={sector.tone}>{signed(sector.diff)}</small>{/if}
                  {:else}
                    <small class="muted">{!row.finished && row.done === i ? i18n.t("flying.here") : "–"}</small>
                    {#if sector.running !== null}
                      {const shown = $derived(estimated(sector.running))}
                      <small class={shown.tone ?? "muted"}>{shown.text}</small>
                    {/if}
                  {/if}
                </div>
                <LapBar sectors={[sector]} />
              </div>
            {/each}
          </div>
        </li>
      {/each}
    </ol>
  {/if}
  {#if outLap}<p class="out-lap">{outLap}</p>{/if}
</Panel>

<style>
  /* Two lines per driver, so that the window can be as narrow as a timing tower. */
  ol {
    position: relative;
    container-type: inline-size;
    margin: 0;
    padding: 0;
    list-style: none;
    font-variant-numeric: tabular-nums;
  }
  li {
    overflow: hidden;
    border-top: 0.2em solid var(--row-gap);
    background: var(--panel);
    --row-gap: color-mix(in srgb, var(--panel) 60%, black);
    --bar-height: 0.35em;
  }
  .name {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.45em;
    height: 2.15em;
    padding-right: 0.6em;
    overflow: hidden;
    background: linear-gradient(90deg, color-mix(in srgb, var(--team) 16%, var(--panel-raised)), var(--panel-raised) 55%);
  }
  /* The driver you clicked: far more of his colour than the others have. */
  li[data-clicked-row] {
    box-shadow: none;
  }
  li[data-clicked-row] .name {
    background: linear-gradient(90deg, color-mix(in srgb, var(--team) 65%, var(--panel-raised)), var(--panel-raised));
  }
  .name > *,
  .times,
  .sector > :global(.lap) {
    position: relative;
    flex: none;
  }
  .position {
    align-self: stretch;
    display: flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    width: 2.6em;
    padding-right: 0.45em;
    background: var(--team);
    color: var(--ink);
    font-weight: 700;
    clip-path: polygon(0 0, 100% 0, calc(100% - 0.65em) 100%, 0 100%);
  }
  .name b {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-display);
    font-weight: 700;
  }
  .lap {
    margin-left: auto;
    font-weight: 700;
  }
  .place {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.35em;
    box-sizing: border-box;
    min-width: 3.3em;
    height: 1.65em;
    padding: 0 0.45em;
    border: 0.1em solid transparent;
    background: var(--panel);
    color: var(--text-soft);
    font-weight: 700;
    transform: skewX(-14deg);
  }
  .place > * {
    transform: skewX(14deg);
  }
  .place small {
    font-weight: 500;
  }
  .place.good {
    background: var(--good);
    color: var(--ink);
  }
  .place.bad {
    background: var(--bad-bg);
    color: var(--bad-soft);
  }
  .place.pole {
    background: var(--fastest);
  }
  /* Expected is an outline; it fills in once the place is real. */
  .place.expected {
    min-width: 5.4em;
    border-color: currentColor;
    background: none;
    color: var(--text-muted);
  }
  .place.expected.good {
    color: var(--good);
  }
  .place.expected.bad {
    color: var(--red-text);
  }
  .sectors {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .sector {
    position: relative;
    overflow: hidden;
    padding: 0.3em 0.5em 0.5em;
    border-left: 1px solid var(--hairline);
  }
  .sector:first-child {
    border-left-color: transparent;
  }
  .sector.now {
    background: color-mix(in srgb, var(--text) 6%, var(--panel));
  }
  .sector.fastest {
    background: color-mix(in srgb, var(--fastest) 15%, var(--panel));
  }
  .times {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    min-height: 1.4em;
    white-space: nowrap;
  }
  .times small {
    font-weight: 700;
  }
  .best {
    color: var(--fastest);
  }
  .own {
    color: var(--good);
  }
  .slower {
    color: var(--alert-yellow);
  }
  .times .muted {
    color: var(--text-muted);
    font-weight: 500;
  }
  /* Passes once behind the text; out of sight until then. */
  .name > .light,
  .light {
    position: absolute;
    inset: 0;
    opacity: 0;
    background: linear-gradient(105deg, transparent 20%, color-mix(in srgb, currentColor 45%, transparent) 50%, transparent 80%);
  }
  .sector :global(i.here) {
    box-shadow: 0 0 0.35em color-mix(in srgb, var(--text) 70%, transparent);
    animation: breathe 1.9s ease-in-out infinite;
  }
  @keyframes breathe {
    50% {
      opacity: 0.45;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sector :global(i.here) {
      animation: none;
    }
  }
  .out-lap {
    margin: 0;
    padding: 0.5em 0.7em;
    border-top: 1px solid var(--hairline);
    color: var(--text-muted);
    font-size: var(--size-small);
  }
  /* A narrower window drops the running lap time first, then puts the difference under the sector time. */
  @container (max-width: 24em) {
    .lap {
      display: none;
    }
    .place {
      margin-left: auto;
    }
  }
  @container (max-width: 22.5em) {
    .times {
      flex-direction: column;
      margin-bottom: 0.25em;
    }
  }
</style>
