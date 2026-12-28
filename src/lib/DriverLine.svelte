<script lang="ts">
  // My driver as one line over the video. The line always stays; a second bar below it shows for a
  // moment what happens to him: a pit stop, an overtake, the Safety Car or a penalty. A window without
  // room for a second bar shows that in the line itself, in place of the gaps.
  import { onMount } from "svelte";
  import type { Car, Moment } from "./coreTypes";
  import { DisplayQueue } from "./displayQueue";
  import { gapChange, isLow, newPass, penaltyIn } from "./driverLine";
  import { driverName } from "./driverName";
  import { penaltyText } from "./driverText";
  import { i18n } from "./i18n/i18n.svelte";
  import { live } from "./live.svelte";
  import { rowSegments } from "./missed";
  import type { OwnStop } from "./pits";
  import { createPlacing } from "./placing.svelte";
  import PlacementFrame from "./PlacementFrame.svelte";
  import { lapTime } from "./quali";
  import type { Penalty } from "./race";
  import { readableColour } from "./rcm";
  import type { FreeStop, NeutralPhase } from "./safetyCar";
  import { settings } from "./settings.svelte";
  import Tyre from "./Tyre.svelte";
  import "./overlay.css";

  type Props = {
    label: string;
    name: string;
    min: { width: number; height: number };
    number: string;
    /** Why there is nothing to show; empty when there is. */
    waiting: string;
    car: Car | null;
    race: boolean;
    ahead: Car | null;
    behind: Car | null;
    aheadRate: number | undefined;
    behindRate: number | undefined;
    /** The stop he is making now, how long it takes, and where he should rejoin. */
    own: OwnStop | null;
    laneTime: string;
    rejoins: string;
    phase: NeutralPhase | null;
    /** What a stop costs him now, under a Safety Car or VSC. */
    stop: FreeStop | null;
    penaltyPlace: number | null;
    /** The race control message window is open: it already shows Safety Cars and penalties. */
    raceControlOpen: boolean;
    /** Shows the driver you clicked: this ends that. */
    back: (() => void) | null;
  };
  let {
    label, name, min, number, waiting, car, race, ahead, behind, aheadRate, behindRate,
    own, laneTime, rejoins, phase, stop, penaltyPlace, raceControlOpen, back,
  }: Props = $props();

  // The label of a window never changes while its page lives.
  // svelte-ignore state_referenced_locally
  const place = createPlacing(label);

  type News = { kind: "pass"; moment: Moment } | { kind: "neutral" } | { kind: "penalty"; penalty: Penalty } | { kind: "stopped"; stop: OwnStop["stop"] };
  let news = $state.raw<News | null>(null);
  const queue = new DisplayQueue<News>({ showMs: () => 6000, gapMs: 300, maxQueued: 2, onChange: (n) => (news = n) });

  onMount(() => {
    const stops = [
      place.start(),
      live.start(),
      settings.start(),
      live.onRaceControl((message) => {
        const penalty = race && !raceControlOpen ? penaltyIn(message, number) : null;
        if (penalty) queue.push({ kind: "penalty", penalty });
      }),
    ];
    return () => {
      stops.forEach((fn) => fn());
      queue.clear();
    };
  });

  // Only what is new since the last time counts: not what had happened already when the window
  // opened, or when another driver took this place.
  let seen: { number: string; moments: readonly Moment[]; phase: NeutralPhase | null; stage: string } | null = null;
  $effect(() => {
    const was = seen;
    if (!car) {
      seen = null;
      if (was) queue.clear();
      return;
    }
    seen = { number, moments: live.moments, phase, stage: own?.stop.stage ?? "" };
    if (!was) return;
    if (was.number !== number) return queue.clear();
    if (!race) return;
    const pass = was.moments === live.moments ? null : newPass(was.moments, live.moments, number, live.field?.lap ?? null);
    if (pass) queue.push({ kind: "pass", moment: pass });
    if (phase && !was.phase && !raceControlOpen) queue.push({ kind: "neutral" });
    if (own && was.stage === "inLane" && own.stop.stage !== "inLane") queue.push({ kind: "stopped", stop: own.stop });
  });

  const from = $derived(own?.stop.positionBefore ?? null);
  /** What the second bar says now. In the pit lane that is the stop, for as long as it takes. */
  const bar = $derived.by(() => {
    if (!car) return null;
    if (race && own?.stop.stage === "inLane") {
      return { tone: "pit", title: [{ text: [i18n.t("driver.inPit"), laneTime].filter(Boolean).join(" · ") }], sub: rejoins };
    }
    if (news?.kind === "stopped") {
      const title = [i18n.t("driver.outLap", { n: own?.count ?? 1 }), laneTime].filter(Boolean).join(" · ");
      return { tone: "pit", title: [{ text: title }], sub: from === null ? "" : `P${from} → P${car.position}` };
    }
    if (news?.kind === "pass") {
      const m = news.moment;
      const gained = m.drivers[0]?.number === number;
      return { tone: gained ? "gain" : "loss", title: rowSegments({ kind: "moment", id: m.id, at: m.at, lap: m.lap, tag: m.tag, moment: m }, i18n.t), sub: "" };
    }
    if (news?.kind === "neutral" && phase) {
      const sub = stop?.rejoin ? i18n.t("driver.stopNow", { from: car.position, to: stop.rejoin }) : "";
      const free = stop?.verdict === "free" || stop?.verdict === "tight" ? ` · ${i18n.t(`sc.${stop.verdict}`)}` : "";
      return { tone: "neutral", title: [{ text: i18n.t(`track.${phase}`) }], sub: sub && sub + free };
    }
    if (news?.kind === "penalty") {
      return { tone: "penalty", title: [{ text: penaltyText(news.penalty) }], sub: penaltyPlace === null ? "" : i18n.t("penalty.place", { p: penaltyPlace }) };
    }
    return null;
  });

  let height = $state(innerHeight);
  const low = $derived(isLow(height));
  const shown = $derived(place.placing ? null : bar);

  const team = $derived(car?.colour ? readableColour(car.colour) : "var(--text)");
  const best = $derived(race ? null : (live.quali?.cars.concat(live.quali.out).find((c) => c.number === number)?.sessionBest ?? null));
  const tyreAge = $derived(car && car.tyreAge !== null ? i18n.t(car.tyreAge === 1 ? "driver.tyreAgeOne" : "driver.tyreAge", { n: car.tyreAge }) : "");
  const status = $derived(
    !car ? "" : car.out ? i18n.t("driver.out") : car.stopped ? i18n.t("crash.stopped") : !race && car.inPit ? i18n.t("driver.inPit") : "",
  );
</script>

{#snippet gap(title: string, other: Car | null, none: string, seconds: number | null | undefined, rate: number | undefined, threat: boolean)}
  <div class="cell">
    {#if other}
      <span class="small"><span class="side">{title}</span><span class="arrow" title={title}>{threat ? "↓" : "↑"}</span> <b {...driverName(other.number)}>{other.tla}</b></span>
      <span class="value">
        <strong>{typeof seconds === "number" ? `${seconds.toFixed(1)} s` : "–"}</strong>
        <small class={{ good: !threat && (rate ?? 0) >= 0.05, bad: threat && (rate ?? 0) >= 0.05 }}>
          {gapChange(rate)}{#if rate !== undefined}<span class="unit">&nbsp;{i18n.t("driver.perLap")}</span>{/if}
        </small>
      </span>
    {:else}
      <span class="small">{none}</span>
    {/if}
  </div>
{/snippet}

{#snippet newsText(news: NonNullable<typeof bar>)}
  <strong>{#each news.title as part, i (i)}<span style={part.colour ? `color: ${readableColour(part.colour)}` : ""}>{part.text}</span>{/each}</strong>
  {#if news.sub}<span class="small">{news.sub}</span>{/if}
{/snippet}

<svelte:window bind:innerHeight={height} />

<main data-tauri-drag-region class={{ low }}>
  <div class={["bar", { telling: low && shown, placing: place.placing }]} style="--stripe: {team}">
    {#if waiting || !car}
      <div class="cell"><span class="small">{waiting}</span></div>
    {:else}
      <div class="cell who">
        {#if back}<button data-no-unlock title={i18n.t("driver.back")} aria-label={i18n.t("driver.back")} onclick={back}>✕</button>{/if}
        <strong class="pos">P{car.position}</strong>
        <span class="name long" {...driverName(car.number, car.colour)}>{car.name || car.tla}</span>
        <span class="name short" {...driverName(car.number, car.colour)}>{car.tla}</span>
        <span class="tyre">
          <Tyre compound={car.compound} />
          {#if tyreAge}<span class="small age">{tyreAge}</span><span class="small laps" title={tyreAge}>{car.tyreAge}</span>{/if}
        </span>
      </div>
      {#if low && shown}
        <div class="cell news {shown.tone}" role="status">{@render newsText(shown)}</div>
      {:else}
      {#if live.stalled}<div class="cell"><span class="small">{i18n.t("panel.stalled")}</span></div>{/if}
      {#if status}<div class="cell wide"><strong>{status}</strong></div>
      {:else if race && !(low && live.stalled)}
        {@render gap(i18n.t("driver.ahead"), ahead, i18n.t("driver.leader"), car.gap, aheadRate, false)}
        {@render gap(i18n.t("driver.behind"), behind, i18n.t("driver.last"), behind?.gap, behindRate, true)}
      {/if}
      {#if best !== null}<div class="cell"><span class="small">{i18n.t("quali.best")}</span><strong>{lapTime(best)}</strong></div>{/if}
      {/if}
    {/if}
  </div>
  {#if shown && !low}
    <div class="bar news {shown.tone}" role="status">
      <div class="cell">{@render newsText(shown)}</div>
    </div>
  {/if}
  {#if place.placing}<PlacementFrame {name} {min} onfinish={place.finish} />{/if}
</main>

<style>
  main {
    position: relative;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 0.3em;
    height: 100vh;
    container-type: size;
    overflow: hidden;
    /* Looks transparent where nothing shows, but is solid enough to catch a click anywhere. */
    background: var(--see-through);
    color: var(--text);
    font-family: var(--font-ui);
    /* The same rule as `lineText` in driverLine.ts, and never too tall for the window. */
    font-size: clamp(11px, min(1.8cqw, 14.9cqh), 28px);
    cursor: grab;
  }
  .bar {
    flex: none;
    display: flex;
    align-items: stretch;
    box-sizing: border-box;
    height: 3.2em;
    border-left: 0.3em solid var(--stripe, var(--f1-red));
    border-radius: var(--corner);
    background: var(--message-bg);
    white-space: nowrap;
    /* Presses fall through to the window, which is a drag region. */
    pointer-events: none;
  }
  .bar:not(.placing) :global([data-no-unlock]) {
    pointer-events: auto;
  }
  .cell {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 0.1em;
    min-width: 0;
    padding: 0 0.9em;
    overflow: hidden;
    line-height: 1.2;
    font-variant-numeric: tabular-nums;
  }
  .cell + .cell {
    border-left: 1px solid var(--hairline);
  }
  .cell > * {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .who {
    flex: 1;
    flex-direction: row;
    align-items: center;
    justify-content: flex-start;
    gap: 0.6em;
  }
  .pos,
  .name {
    flex: none;
    font-family: var(--font-display);
    font-size: 1.15em;
    font-weight: 700;
  }
  .name.long {
    flex: 0 1 auto;
  }
  .short,
  .laps,
  .arrow {
    display: none;
  }
  .tyre {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 0.4em;
  }
  .small,
  small {
    color: var(--text-soft);
    font-size: var(--size-small);
  }
  .small b {
    color: var(--text);
  }
  .good {
    color: var(--closing);
  }
  .bad {
    color: var(--bad);
  }
  button {
    flex: none;
    padding: 0 0.45em;
    border: 0;
    border-radius: var(--corner);
    background: var(--text);
    color: var(--ink);
    font: inherit;
    font-weight: 700;
    cursor: pointer;
  }
  button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
  }
  .news.pit {
    --stripe: var(--pit-orange);
  }
  .news.gain {
    --stripe: var(--closing);
  }
  .news.loss {
    --stripe: var(--bad);
  }
  .news.neutral {
    --stripe: var(--alert-yellow);
  }
  .news.penalty {
    --stripe: var(--flag-red);
  }
  /* Too low for two rows of text: everything next to each other, over the full height. */
  .low {
    font-size: clamp(11px, min(1.8cqw, 42cqh), 28px);
  }
  .low .bar {
    height: min(100%, 2.4em);
  }
  .low .cell:not(.who) {
    flex-direction: row;
    align-items: center;
    justify-content: flex-start;
    gap: 0.6em;
  }
  .low .cell > :global(*) {
    flex-shrink: 0;
  }
  .low .cell > .name.long,
  .low .news > .small {
    flex-shrink: 1;
  }
  .low .unit,
  .telling .age,
  .telling .name.long {
    display: none;
  }
  .telling .name.short {
    display: inline;
  }
  .low .telling .laps {
    display: none;
  }
  .telling .who {
    flex: none;
  }
  .telling .news {
    flex: 1;
    border-left: 0.3em solid var(--stripe);
  }
  /* Less room: a short name and no age of the tyre, then no tyre. */
  @container (max-width: 46em) {
    .name.long,
    .unit,
    .age {
      display: none;
    }
    .name.short {
      display: inline;
    }
  }
  @container (max-width: 36em) {
    .cell {
      padding: 0 0.55em;
    }
    .tyre {
      display: none;
    }
  }
  @container (max-width: 28em) {
    small {
      display: none;
    }
  }
  /* On one row the texts need more width. */
  @container (max-width: 72em) {
    .low .name.long {
      display: none;
    }
    .low .name.short {
      display: inline;
    }
  }
  @container (max-width: 54em) {
    .low .age {
      display: none;
    }
    .low .laps {
      display: inline;
    }
  }
  @container (max-width: 42em) {
    .low .cell {
      padding: 0 0.55em;
    }
    .low .side {
      display: none;
    }
    .low .arrow {
      display: inline;
    }
  }
  @container (max-width: 30em) {
    .telling .name.short {
      display: none;
    }
  }
</style>
