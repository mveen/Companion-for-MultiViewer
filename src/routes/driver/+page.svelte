<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { clickedSlot } from "../../lib/clicked";
  import DriverLine from "../../lib/DriverLine.svelte";
  import { fitView, LINE_MIN_WIDTH, PANEL_MIN_HEIGHT } from "../../lib/driverLine";
  import { clickDriver, driverName } from "../../lib/driverName";
  import { penaltyText, trendText } from "../../lib/driverText";
  import { listenAll } from "../../lib/events";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import SafetyCarLadder from "../../lib/SafetyCarLadder.svelte";
  import { ladder as gapLadder, neutralPhase, stopCost } from "../../lib/safetyCar";
  import { currentStop, rejoinAfterEntry, type Rejoin } from "../../lib/pits";
  import { placeWithPenalties } from "../../lib/penalties";
  import { momentText } from "../../lib/missed";
  import { isPlacing } from "../../lib/placing";
  import { closingRate, isNeutralised, messagesFor, openPenalties, seconds } from "../../lib/race";
  import { readableColour } from "../../lib/rcm";
  import { settings } from "../../lib/settings.svelte";
  import Tyre from "../../lib/Tyre.svelte";
  import { lossText, rateText, rowFor } from "../../lib/tyres";
  import { lapTime } from "../../lib/quali";
  import { againstPace, practicePace, wearText } from "../../lib/weekend";
  import { waitingKey } from "../../lib/windowData";
  import { buildDriverMenu, pickedDriver, setDriverMenu } from "../../lib/windowMenu";
  import { DRIVER_LABELS, minSize } from "../../lib/windows";

  const MIN = minSize("driver");
  const label = getCurrentWindow().label;
  const slot = Math.max(0, Number(label.replace("driver", "")) - 1);

  // The driver you clicked in any window takes the place of your own for a while.
  let open = $state<readonly boolean[]>([]);
  let raceControlOpen = $state(false);
  const view = $derived(settings.value.driverViews[slot] ?? "panel");
  const guest = $derived(clickedSlot(live.clicked, settings.value.drivers, open, settings.value.driverViews) === slot);
  const number = $derived(guest ? live.clicked! : (settings.value.drivers[slot] ?? ""));
  const connected = $derived(live.connection?.kind === "connected");
  const field = $derived(connected ? live.field : null);
  const index = $derived(field?.cars.findIndex((c) => c.number === number) ?? -1);
  const car = $derived(index >= 0 ? field!.cars[index] : null);
  const ahead = $derived(index > 0 ? field!.cars[index - 1] : null);
  const behind = $derived(index >= 0 ? (field!.cars[index + 1] ?? null) : null);

  const waiting = $derived.by(() => {
    if (!number) return i18n.t("driver.choose");
    const key = waitingKey(live.connection, !!field && field.cars.length > 0);
    if (key) return i18n.t(key);
    return car ? "" : i18n.t("driver.absent", { n: number });
  });

  // Right-click: "Switch driver", grouped by team, like MultiViewer's "Switch Stream".
  onMount(() => {
    setDriverMenu(() =>
      buildDriverMenu(connected ? (live.field?.cars ?? []) : [], number, i18n.t("menu.switchDriver")),
    );
    let alive = true;
    let stop: (() => void) | undefined;
    void listen("driver-picked", (e) => {
      const picked = pickedDriver(e.payload, label);
      if (picked === null) return;
      if (guest) clickDriver(number);
      settings.update({ drivers: settings.value.drivers.map((n, i) => (i === slot ? picked : n)) });
    }).then((fn) => {
      if (alive) stop = fn;
      else fn();
    });
    const look = () =>
      invoke<Record<string, boolean>>("overlay_visibility")
        .then((v) => {
          open = DRIVER_LABELS.map((l) => v[l] === true);
          raceControlOpen = v.racecontrol === true;
        })
        .catch(() => {});
    const stopLooking = listenAll({ "overlay-visibility": () => void look() });
    void look();
    return () => {
      alive = false;
      stop?.();
      stopLooking();
      setDriverMenu(null);
    };
  });

  // A line needs another size than a panel.
  async function fit() {
    try {
      const [x, y, width, height] = await invoke<number[]>("window_bounds");
      const { availLeft: left, availTop: top, availWidth, availHeight } = screen as Screen & { availLeft?: number; availTop?: number };
      const room = left === undefined || top === undefined ? null : { x: left, y: top, width: availWidth, height: availHeight };
      const next = fitView(view, { x, y, width, height }, room);
      if (next) await invoke("set_window_bounds", { x: next.x, y: next.y, w: next.width, h: next.height, minW: MIN.width, minH: MIN.height });
    } catch (e) {
      console.error("could not fit the window to its view", e);
    }
  }
  $effect(() => {
    void view;
    void fit();
  });
  // A setup can give an open window the size of the other view. While it is being placed the size is the user's.
  let later: ReturnType<typeof setTimeout> | undefined;
  function resized() {
    clearTimeout(later);
    later = setTimeout(() => {
      invoke("placing_state")
        .then((state) => (isPlacing(state, label) ? undefined : fit()))
        .catch(() => {});
    }, 300);
  }

  const lapText = $derived(
    field?.race && field.lap !== null && field.totalLaps !== null
      ? i18n.t("driver.lap", { lap: field.lap, total: field.totalLaps })
      : "",
  );

  const skip = $derived(settings.value.battle.skipAfter);
  const aheadRate = $derived(car && ahead ? closingRate(car, ahead.number, skip)?.rate : undefined);
  const behindRate = $derived(car && behind ? closingRate(behind, car.number, skip)?.rate : undefined);
  // In the pits the gaps change by the second and mean little, and behind a Safety Car, under a
  // VSC or a red flag nobody may overtake: no "in overtake range" then.
  const canPass = $derived(!!car && !car.inPit && !car.stopped && !isNeutralised(live.snapshot?.track));
  const threatened = $derived(canPass && !!behind && behind.gap !== null && behind.gap <= settings.value.battle.nowGap);
  const hunting = $derived(canPass && !!car && car.gap !== null && car.gap <= settings.value.battle.nowGap);

  const wear = $derived(connected ? rowFor(live.tyres, number) : null);
  const ruleText = $derived(
    wear?.rule === "needed" ? i18n.t("tyres.ruleNeeded") : wear?.rule === "wet" ? i18n.t("tyres.ruleWet") : "",
  );

  // Safety Car calculator: only while a Safety Car or VSC is out in a race.
  const phase = $derived(field?.race ? neutralPhase(live.snapshot) : null);
  const scLoss = $derived(phase ? stopCost(live.pits, settings.value, live.circuit, phase).now : 0);
  const scLadder = $derived(phase ? gapLadder(field, live.pits, number, scLoss) : null);

  // The stop he is making now: a label in the title bar, and in a race a block with
  // the stopwatch, where he went in and where he is expected to rejoin.
  const own = $derived(connected && car && !car.out && !car.stopped ? currentStop(live.pits, number) : null);
  const inLane = $derived(own?.stop.stage === "inLane");
  const badge = $derived(
    own
      ? { text: i18n.t(inLane ? "driver.pitBadge" : "driver.outLapBadge"), outline: !inLane }
      : car?.inPit && !car.out
        ? { text: i18n.t("driver.pitBadge") }
        : null,
  );
  const pitCost = $derived(own && inLane && field?.race ? stopCost(live.pits, settings.value, live.circuit, phase).now : 0);
  const expected = $derived(own && inLane && field?.race ? rejoinAfterEntry(field, live.pits, own.stop, pitCost) : null);
  function rejoinText(r: Rejoin) {
    const where = i18n.t("driver.rejoinsAround", { p: r.position });
    if (r.ahead && r.behind) return `${where}, ${i18n.t("driver.between", { a: r.ahead.tla, b: r.behind.tla })}`;
    if (r.ahead) return `${where}, ${i18n.t("driver.behindCar", { a: r.ahead.tla })}`;
    if (r.behind) return `${where}, ${i18n.t("driver.aheadOfCar", { b: r.behind.tla })}`;
    return where;
  }
  const laneTime = $derived.by(() => {
    if (!own) return "";
    if (inLane) return own.elapsed === null ? "" : `${Math.floor(own.elapsed)} s`;
    const t = own.stop.pitLane;
    return t === null ? "" : `${own.stop.official ? "" : "~"}${seconds(t)} s`;
  });

  // From the weekend: long-run pace in practice.
  const weekend = $derived(connected ? live.weekend : null);
  const pace = $derived(practicePace(weekend, number));
  const vsNow = $derived(field?.race && pace ? againstPace(pace.rank, car?.position) : null);
  const tyreName = (c: string | null) => (c ? i18n.t(`longruns.tyreName.${c as "SOFT" | "MEDIUM" | "HARD"}`) : "");

  const penalties = $derived(connected ? openPenalties(live.moments, number) : []);
  const penaltyPlace = $derived(placeWithPenalties(field, live.pits, number));
  const messages = $derived(connected ? messagesFor(live.moments, number, 4) : []);
</script>

<svelte:window onresize={resized} />

{#if view === "line"}
  <DriverLine
    {label} name={i18n.t("window.driver")} min={{ width: LINE_MIN_WIDTH, height: MIN.height }} {number} {waiting} {car} race={field?.race === true}
    {ahead} {behind} {aheadRate} {behindRate} {own} {laneTime} rejoins={expected ? rejoinText(expected) : ""}
    {phase} stop={scLadder?.stop ?? null} {penaltyPlace} {raceControlOpen} back={guest ? () => clickDriver(number) : null}
  />
{:else}
<Panel
  {label}
  name={i18n.t(guest ? "driver.clicked" : "window.driver")}
  guest={guest ? { hint: i18n.t("driver.back"), back: () => clickDriver(number) } : null}
  {badge}
  min={{ width: MIN.width, height: PANEL_MIN_HEIGHT }} right={lapText} scale={[27, 38]}
>
  {#if waiting || !car || !field}
    <p class="empty">{waiting}</p>
  {:else}
    <section class="who" style="--team: {car.colour ? readableColour(car.colour) : 'var(--text)'}">
      <strong class="pos">P{car.position}</strong>
      <div class="name">
        <h2 {...driverName(car.number)}>{car.name || car.tla}</h2>
        <p>{car.team} · {car.number}</p>
      </div>
      <div class="tyre">
        <Tyre compound={car.compound} />
        {#if car.tyreAge !== null}<small>{i18n.t(car.tyreAge === 1 ? "driver.tyreAgeOne" : "driver.tyreAge", { n: car.tyreAge })}</small>{/if}
      </div>
    </section>

    {#if wear && !car.out}
      <section class="wear">
        <span class="first"><span class="side">{i18n.t("driver.tyreWear")}</span></span>
        {#if wear.loss === null}
          <span class="muted">{i18n.t("driver.tyreCollecting")}</span>
        {:else}
          <strong>{i18n.t("driver.tyreLoss", { s: lossText(wear.loss) })}</strong>
        {/if}
        {#if wear.trend === "cliff"}
          <small class="cliff">{i18n.t("tyres.cliff")} {rateText(wear.trendRate ?? 0)} s</small>
        {:else if wear.trend === "rising"}
          <small class="bad">{i18n.t("tyres.rising", { s: rateText(wear.trendRate ?? 0) })}</small>
        {/if}
        {#if ruleText}<small class="muted">{ruleText}</small>{/if}
      </section>
    {/if}

    {#if pace && !car.out}
      <section class="weekend">
        <span class="side">{i18n.t("driver.practicePace")}</span>
        <span class="line">
          {#if pace.rank !== null}
            <strong>P{pace.rank}</strong>
            {#if vsNow !== null}
              <small class={{ good: vsNow > 0, bad: vsNow < 0 }} title={i18n.t("driver.paceVsNowTitle")}
                >{vsNow > 0 ? `▲ ${vsNow}` : vsNow < 0 ? `▼ ${-vsNow}` : "="}</small
              >
            {/if}
          {:else}
            <span class="muted">{i18n.t("driver.noRunOn", { tyre: tyreName(pace.compound) })}</span>
          {/if}
          {#if pace.run}
            <span class="detail"><Tyre compound={pace.run.compound} />{lapTime(pace.run.average)} · {wearText(pace.run.wear)} {i18n.t("driver.perLap")}</span>
          {/if}
        </span>
      </section>
    {/if}

    {#if phase && scLadder}<SafetyCarLadder ladder={scLadder} {phase} loss={scLoss} />{/if}

    {#if car.out}<p class="badge">{i18n.t("driver.out")}</p>
    {:else if car.stopped}<p class="badge stopped">{i18n.t("crash.stopped")}</p>
    {:else if own && field.race}
      <section class="pit">
        <div class="top">
          <b>{i18n.t(inLane ? "driver.pitLane" : "driver.outLap", { n: own.count })}</b>
          {#if laneTime}<strong>{laneTime}</strong>{/if}
        </div>
        {#if inLane}
          <p>
            {#if own.stop.positionBefore !== null}{i18n.t("driver.inAt", { p: own.stop.positionBefore })}{/if}
            {#if expected}{#if own.stop.positionBefore !== null}<span class="arrow">→</span>{/if}{rejoinText(expected)}{/if}
          </p>
        {:else}
          <p class="change">
            {#if own.stop.positionBefore !== null}<span>P{own.stop.positionBefore} <span class="arrow">→</span> P{car.position}</span>{/if}
            {#if own.stop.compoundBefore && own.stop.compoundAfter}
              <span class="tyres"
                ><Tyre compound={own.stop.compoundBefore} /><span class="arrow">→</span><Tyre compound={own.stop.compoundAfter} />
                {#if own.stop.newAfter}<small class="new">{i18n.t("driver.newTyres")}</small>{/if}</span
              >
            {/if}
          </p>
        {/if}
      </section>
    {:else if car.inPit}<p class="badge">{i18n.t("driver.inPit")}</p>{/if}
    {#each penalties as penalty, i (i)}
      <p class="badge penalty"><b>{penaltyText(penalty)}</b> {i18n.t("driver.notServed")}</p>
    {/each}
    {#if penaltyPlace !== null}<p class="badge">{i18n.t("penalty.place", { p: penaltyPlace })}</p>{/if}

    {#if field.race}
      <section class="gap">
        <span class="side">{i18n.t("driver.ahead")}</span>
        {#if ahead}
          <span class="other"><span {...driverName(ahead.number)}>{ahead.tla}</span></span>
          <strong>{car.gap === null ? "–" : `${car.gap.toFixed(1)} s`}</strong>
          <small class={{ good: (aheadRate ?? 0) >= 0.05 }}>{trendText(aheadRate, false)}</small>
          {#if hunting}<small class="range">{i18n.t("driver.range")}</small>{/if}
        {:else}
          <span class="other wide">{i18n.t("driver.leader")}</span>
        {/if}
      </section>
      <section class="gap">
        <span class="side">{i18n.t("driver.behind")}</span>
        {#if behind}
          <span class="other"><span {...driverName(behind.number)}>{behind.tla}</span></span>
          <strong>{behind.gap === null ? "–" : `${behind.gap.toFixed(1)} s`}</strong>
          <small class={{ bad: (behindRate ?? 0) >= 0.05 }}>{trendText(behindRate, true)}</small>
          {#if threatened}<small class="range">{i18n.t("driver.range")}</small>{/if}
        {:else}
          <span class="other wide">{i18n.t("driver.last")}</span>
        {/if}
      </section>
    {/if}

    <h3>{i18n.t("driver.messages")}</h3>
    <ul>
      {#each messages as m (m.id)}
        <li>
          {#if m.lap !== null}<span class="lap">{i18n.t("raceControl.lap", { lap: m.lap })}</span>{/if}
          {momentText(m, i18n.t)}
        </li>
      {:else}
        <li class="none">{i18n.t("driver.noMessages")}</li>
      {/each}
    </ul>
  {/if}
</Panel>
{/if}

<style>
  h2,
  h3,
  p {
    margin: 0;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 0.6em;
    padding: 0.8em;
    border-bottom: 1px solid var(--hairline);
  }
  .pos {
    font-family: var(--font-display);
    font-size: 2em;
  }
  .name {
    flex: 1;
    min-width: 0;
  }
  .name h2 {
    font-family: var(--font-display);
    font-size: 1.15em;
    color: var(--team);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .name p {
    color: var(--text-muted);
    font-size: var(--size-small);
  }
  .tyre {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.2em;
  }
  .tyre small {
    color: var(--text-muted);
    font-size: var(--size-label);
  }
  .badge {
    margin: 0.5em 0.8em 0;
    padding: 0.35em 0.6em;
    border-radius: var(--corner);
    background: var(--panel-raised);
  }
  .pit {
    margin: 0.5em 0.8em 0;
    padding: 0.5em 0.7em;
    border-left: 3px solid var(--pit-orange);
    background: color-mix(in srgb, var(--pit-orange) 18%, var(--panel));
  }
  .pit .top {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 0.6em;
  }
  .pit .top b {
    color: var(--pit-orange);
    font-size: var(--size-small);
    text-transform: uppercase;
  }
  .pit .top strong {
    font-size: 1.3em;
    font-variant-numeric: tabular-nums;
  }
  .pit p {
    margin-top: 0.2em;
    color: var(--text-soft);
    font-size: var(--size-small);
  }
  .pit .change {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3em 0.9em;
  }
  .pit .tyres {
    display: inline-flex;
    align-items: center;
    gap: 0.3em;
  }
  .pit .arrow {
    margin: 0 0.3em;
    color: var(--text-muted);
  }
  .pit .tyres .arrow {
    margin: 0;
  }
  .pit .new {
    padding: 0 0.35em;
    border-radius: var(--corner);
    background: var(--good-bg);
    color: var(--good-soft);
    font-size: var(--size-label);
    font-weight: 700;
    text-transform: uppercase;
  }
  .badge.stopped,
  .badge.penalty {
    background: var(--flag-red);
    color: var(--text);
  }
  .badge.stopped {
    margin-bottom: 0.5em;
    font-weight: 700;
  }
  .gap {
    display: grid;
    grid-template-columns: 5.5em 1fr auto;
    align-items: baseline;
    gap: 0.1em 0.5em;
    padding: 0.6em 0.8em;
    border-bottom: 1px solid var(--hairline);
  }
  .side {
    color: var(--text-muted);
    font-size: var(--size-label);
    text-transform: uppercase;
  }
  .other {
    font-weight: 700;
  }
  .wide {
    grid-column: span 2;
  }
  .gap strong {
    font-size: 1.3em;
    font-variant-numeric: tabular-nums;
  }
  .gap small {
    grid-column: 2 / -1;
    color: var(--text-soft);
    font-size: var(--size-small);
  }
  .gap small.good {
    color: var(--closing);
  }
  .gap small.bad {
    color: var(--bad);
  }
  .gap small.range {
    justify-self: start;
    padding: 0 0.4em;
    border-radius: var(--corner);
    background: var(--alert-yellow);
    color: var(--ink);
    font-weight: 700;
  }
  .wear {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.2em 0.5em;
    padding: 0.5em 0.8em;
    border-bottom: 1px solid var(--hairline);
    font-variant-numeric: tabular-nums;
  }
  /* As wide as the first column of the lines below it. */
  .wear .first {
    width: 5.5em;
  }
  .wear small {
    font-size: var(--size-small);
  }
  .wear .cliff {
    padding: 0 0.4em;
    border-radius: var(--corner);
    background: var(--alert-yellow);
    color: var(--ink);
    font-weight: 700;
  }
  .wear .bad {
    color: var(--bad);
  }
  .muted {
    color: var(--text-muted);
  }
  .weekend {
    display: grid;
    grid-template-columns: 5.5em 1fr;
    align-items: center;
    gap: 0.35em 0.5em;
    padding: 0.5em 0.8em;
    border-bottom: 1px solid var(--hairline);
    font-variant-numeric: tabular-nums;
  }
  .weekend .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25em 0.5em;
  }
  .weekend strong {
    font-size: 1.15em;
  }
  .weekend small {
    font-size: var(--size-small);
  }
  .weekend .good {
    color: var(--closing);
    font-weight: 700;
  }
  .weekend .bad {
    color: var(--bad);
    font-weight: 700;
  }
  .weekend .detail {
    display: inline-flex;
    align-items: center;
    gap: 0.35em;
    color: var(--text-soft);
    font-size: var(--size-small);
  }
  h3 {
    padding: 0.6em 0.9em 0.2em;
    color: var(--text-muted);
    font-size: var(--size-label);
    text-transform: uppercase;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0 0.8em 0.6em;
    overflow: hidden;
    font-size: var(--size-small);
  }
  li {
    padding: 0.25em 0;
  }
  .lap {
    margin-right: 0.4em;
    color: var(--text-muted);
  }
  .none {
    color: var(--text-muted);
  }
</style>
