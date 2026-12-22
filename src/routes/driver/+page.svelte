<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import SafetyCarLadder from "../../lib/SafetyCarLadder.svelte";
  import { ladder as gapLadder, neutralPhase, stopCost } from "../../lib/safetyCar";
  import { currentStop, rejoinAfterEntry, type Rejoin } from "../../lib/pits";
  import { momentText } from "../../lib/missed";
  import { closingRate, messagesFor, openPenalties, seconds, type Penalty } from "../../lib/race";
  import { readableColour } from "../../lib/rcm";
  import { settings } from "../../lib/settings.svelte";
  import Tyre from "../../lib/Tyre.svelte";
  import { lossText, rateText, rowFor } from "../../lib/tyres";
  import { lapTime } from "../../lib/quali";
  import { againstPace, DRY, practicePace, tyresLeft, wearText } from "../../lib/weekend";
  import { waitingKey } from "../../lib/windowData";
  import { buildDriverMenu, pickedDriver, setDriverMenu } from "../../lib/windowMenu";

  const MIN = { width: 260, height: 280 };
  const label = getCurrentWindow().label;
  const slot = Math.max(0, Number(label.replace("driver", "")) - 1);

  const number = $derived(settings.value.drivers[slot] ?? "");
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
      settings.update({ drivers: settings.value.drivers.map((n, i) => (i === slot ? picked : n)) });
    }).then((fn) => {
      if (alive) stop = fn;
      else fn();
    });
    return () => {
      alive = false;
      stop?.();
      setDriverMenu(null);
    };
  });

  const lapText = $derived(
    field?.race && field.lap !== null && field.totalLaps !== null
      ? i18n.t("driver.lap", { lap: field.lap, total: field.totalLaps })
      : "",
  );

  function trend(rate: number | undefined, closing: "driver.closing" | "driver.threatClosing", losing: "driver.losing" | "driver.threatLosing") {
    if (rate === undefined) return "";
    if (Math.abs(rate) < 0.05) return i18n.t("driver.steady");
    return i18n.t(rate > 0 ? closing : losing, { s: seconds(Math.abs(rate)) });
  }

  const skip = $derived(settings.value.battle.skipAfter);
  const aheadRate = $derived(car && ahead ? closingRate(car, ahead.number, skip)?.rate : undefined);
  const behindRate = $derived(car && behind ? closingRate(behind, car.number, skip)?.rate : undefined);
  // In the pits the gaps change by the second and mean little: no "in overtake range" then.
  const threatened = $derived(!car?.inPit && !!behind && behind.gap !== null && behind.gap <= settings.value.battle.nowGap);
  const hunting = $derived(!!car && !car.inPit && car.gap !== null && car.gap <= settings.value.battle.nowGap);

  function penaltyText(p: Penalty) {
    if (p.kind === "seconds") return i18n.t("driver.penaltySeconds", { n: p.seconds });
    return i18n.t(p.kind === "driveThrough" ? "driver.driveThrough" : "driver.stopGo");
  }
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
  const own = $derived(connected && car && !car.out ? currentStop(live.pits, number) : null);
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

  // From the weekend: long-run pace in practice, and the tyre sets still in hand.
  const weekend = $derived(connected ? live.weekend : null);
  const pace = $derived(practicePace(weekend, number));
  const vsNow = $derived(field?.race && pace ? againstPace(pace.rank, car?.position) : null);
  const allocation = $derived(weekend?.sprint ? settings.value.tyreAllocation.sprint : settings.value.tyreAllocation.normal);
  const left = $derived(tyresLeft(weekend?.drivers.find((d) => d.number === number), allocation));
  const tyreName = (c: string | null) => (c ? i18n.t(`longruns.tyreName.${c as "SOFT" | "MEDIUM" | "HARD"}`) : "");

  const penalties = $derived(connected ? openPenalties(live.moments, number) : []);
  const messages = $derived(connected ? messagesFor(live.moments, number, 4) : []);
</script>

<Panel {label} name={i18n.t("window.driver")} {badge} min={MIN} right={lapText} scale={[27, 38]}>
  {#if waiting || !car || !field}
    <p class="empty">{waiting}</p>
  {:else}
    <section class="who" style="--team: {car.colour ? readableColour(car.colour) : 'var(--text)'}">
      <strong class="pos">P{car.position}</strong>
      <div class="name">
        <h2>{car.name || car.tla}</h2>
        <p>{car.team} · {car.number}</p>
      </div>
      <div class="tyre">
        <Tyre compound={car.compound} />
        {#if car.tyreAge !== null}<small>{i18n.t("driver.tyreAge", { n: car.tyreAge })}</small>{/if}
      </div>
    </section>

    {#if wear && !car.out}
      <section class="wear">
        <span class="side">{i18n.t("driver.tyreWear")}</span>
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

    {#if (pace || left) && !car.out}
      <section class="weekend">
        {#if pace}
          <span class="side">{i18n.t("driver.practicePace")}</span>
          <span class="line">
            {#if pace.rank !== null}
              <strong>P{pace.rank}</strong>
              {#if vsNow !== null}
                <small class:good={vsNow > 0} class:bad={vsNow < 0} title={i18n.t("driver.paceVsNowTitle")}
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
        {/if}
        {#if left}
          <span class="side">{i18n.t("driver.tyresLeft")}</span>
          <span class="line sets">
            {#each DRY as c (c)}
              {#each Array(left.fresh[c]) as _, i (i)}<Tyre compound={c} />{/each}
            {/each}
            <small class="muted">{i18n.t("driver.newSets")}</small>
            {#each left.used as set, i (i)}
              <span class="used"><Tyre compound={set.compound} /><small>{set.laps}</small></span>
            {/each}
          </span>
        {/if}
      </section>
    {/if}

    {#if phase && scLadder}<SafetyCarLadder ladder={scLadder} {phase} loss={scLoss} />{/if}

    {#if car.out}<p class="badge">{i18n.t("driver.out")}</p>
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

    {#if field.race}
      <section class="gap">
        <span class="side">{i18n.t("driver.ahead")}</span>
        {#if ahead}
          <span class="other">{ahead.tla}</span>
          <strong>{car.gap === null ? "–" : `${car.gap.toFixed(1)} s`}</strong>
          <small class:good={(aheadRate ?? 0) >= 0.05}>{trend(aheadRate, "driver.closing", "driver.losing")}</small>
          {#if hunting}<small class="range">{i18n.t("driver.range")}</small>{/if}
        {:else}
          <span class="other wide">{i18n.t("driver.leader")}</span>
        {/if}
      </section>
      <section class="gap">
        <span class="side">{i18n.t("driver.behind")}</span>
        {#if behind}
          <span class="other">{behind.tla}</span>
          <strong>{behind.gap === null ? "–" : `${behind.gap.toFixed(1)} s`}</strong>
          <small class:bad={(behindRate ?? 0) >= 0.05}>{trend(behindRate, "driver.threatClosing", "driver.threatLosing")}</small>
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

<style>
  h2,
  h3,
  p {
    margin: 0;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 0.8em;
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
    font-size: 0.85em;
  }
  .tyre {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.2em;
  }
  .tyre small {
    color: var(--text-muted);
    font-size: 0.75em;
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
    font-size: 0.85em;
    text-transform: uppercase;
  }
  .pit .top strong {
    font-size: 1.3em;
    font-variant-numeric: tabular-nums;
  }
  .pit p {
    margin-top: 0.2em;
    color: var(--text-soft);
    font-size: 0.85em;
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
    background: #1f5e37;
    color: #b8f5c9;
    font-size: 0.8em;
    font-weight: 700;
    text-transform: uppercase;
  }
  .badge.penalty {
    background: var(--flag-red);
    color: #fff;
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
    font-size: 0.8em;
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
    font-size: 0.8em;
  }
  .gap small.good {
    color: #4fd08a;
  }
  .gap small.bad {
    color: #ff8a7a;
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
    gap: 0.2em 0.6em;
    padding: 0.5em 0.8em;
    border-bottom: 1px solid var(--hairline);
    font-variant-numeric: tabular-nums;
  }
  .wear .side {
    width: 5.5em;
  }
  .wear small {
    font-size: 0.8em;
  }
  .wear .cliff {
    padding: 0 0.4em;
    border-radius: var(--corner);
    background: var(--alert-yellow);
    color: var(--ink);
    font-weight: 700;
  }
  .wear .bad {
    color: #ff8a7a;
  }
  .muted {
    color: var(--text-muted);
  }
  .weekend {
    display: grid;
    grid-template-columns: 5.5em 1fr;
    align-items: center;
    gap: 0.35em 0.6em;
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
    font-size: 0.8em;
  }
  .weekend .good {
    color: #4fd08a;
    font-weight: 700;
  }
  .weekend .bad {
    color: #ff8a7a;
    font-weight: 700;
  }
  .weekend .detail {
    display: inline-flex;
    align-items: center;
    gap: 0.35em;
    color: var(--text-soft);
    font-size: 0.85em;
  }
  .weekend .sets {
    gap: 0.2em;
  }
  .weekend .used {
    display: inline-flex;
    align-items: center;
    gap: 0.15em;
    margin-left: 0.3em;
    opacity: 0.5;
  }
  h3 {
    padding: 0.6em 0.9em 0.2em;
    color: var(--text-muted);
    font-size: 0.75em;
    text-transform: uppercase;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0 0.8em 0.6em;
    overflow: hidden;
    font-size: 0.85em;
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
