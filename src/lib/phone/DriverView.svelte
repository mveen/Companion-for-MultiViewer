<script lang="ts">
  // "My driver" on the phone: position, gaps, tyres, and the latest moments of the race.
  import { penaltyText, trendText } from "../driverText";
  import { i18n } from "../i18n/i18n.svelte";
  import { live } from "../live.svelte";
  import { placeWithPenalties } from "../penalties";
  import { closingRate, filterMoments, isNeutralised, openPenalties } from "../race";
  import { readableColour } from "../rcm";
  import { settings } from "../settings.svelte";
  import Tyre from "../Tyre.svelte";
  import { lossText, rateText, rowFor } from "../tyres";
  import { link } from "./link.svelte";
  import { momentRow } from "./moments";
  import MomentRow from "./MomentRow.svelte";
  import { session } from "./session.svelte";

  const LATEST = 3;

  const field = $derived(session.field);
  const car = $derived(session.car);
  const index = $derived(car && field ? field.cars.indexOf(car) : -1);
  const ahead = $derived(index > 0 ? field!.cars[index - 1] : null);
  const behind = $derived(index >= 0 ? (field!.cars[index + 1] ?? null) : null);
  const skip = $derived(settings.value.battle.skipAfter);
  const aheadRate = $derived(car && ahead ? closingRate(car, ahead.number, skip)?.rate : undefined);
  const behindRate = $derived(car && behind ? closingRate(behind, car.number, skip)?.rate : undefined);
  // No "in overtake range" in the pits or while nobody may overtake (as in My driver on the Mac).
  const canPass = $derived(!!car && !car.inPit && !car.stopped && !isNeutralised(live.snapshot?.track));
  const near = (gap: number | null | undefined) => canPass && typeof gap === "number" && gap <= settings.value.battle.nowGap;
  const wear = $derived(rowFor(live.tyres, session.number));
  const penalties = $derived(openPenalties(live.moments, session.number));
  const penaltyPlace = $derived(placeWithPenalties(field, live.pits, session.number));
  const status = $derived(!car ? "" : car.out ? i18n.t("driver.out") : car.stopped ? i18n.t("crash.stopped") : car.inPit ? i18n.t("driver.inPit") : "");
  const latest = $derived(filterMoments(live.moments, "all", []).slice(0, LATEST));
  const byName = $derived([...(field?.cars ?? [])].sort((a, b) => (a.tla || a.number).localeCompare(b.tla || b.number)));
</script>

{#snippet gap(side: string, tla: string | null, none: string, value: number | null, trend: string, tone: string)}
  <div class="line">
    <span class="side">{side}</span>
    {#if tla === null}
      <span class="wide">{none}</span>
    {:else}
      <b>{tla}</b>
      <strong>{value === null ? "–" : `${value.toFixed(1)} s`}</strong>
      <small class={tone}>{trend}</small>
      {#if near(value)}<small class="range">{i18n.t("driver.range")}</small>{/if}
    {/if}
  </div>
{/snippet}

<label class="who" style="--team: {car?.colour ? readableColour(car.colour) : 'var(--text)'}">
  {#if car}
    <strong class="pos">P{car.position}</strong>
    <span class="name">
      <b>{car.name || car.tla}</b>
      <small>{car.team}</small>
    </span>
    <span class="tyre">
      <Tyre compound={car.compound} />
      {#if car.tyreAge !== null}<small>{i18n.t(car.tyreAge === 1 ? "driver.tyreAgeOne" : "driver.tyreAge", { n: car.tyreAge })}</small>{/if}
    </span>
  {:else}
    <span class="pick">{session.number ? i18n.t("driver.absent", { n: session.number }) : i18n.t("phone.pickDriver")} ▾</span>
  {/if}
  <!-- Lies invisibly over the name: a tap opens the phone's own list. -->
  <select aria-label={i18n.t("phone.pickDriver")} value={car?.number ?? ""} onchange={(e) => link.save({ driver: e.currentTarget.value })}>
    {#if !car}<option value="" disabled>{i18n.t("phone.pickDriver")}</option>{/if}
    {#each byName as c (c.number)}<option value={c.number}>{c.tla ? `${c.tla}: ${c.name}` : c.number}</option>{/each}
  </select>
</label>

{#if car}
  {#if status}<p class={["badge", { bad: car.stopped || car.out }]}>{status}</p>{/if}
  {#each penalties as penalty, i (i)}
    <p class="badge bad"><b>{penaltyText(penalty)}</b> {i18n.t("driver.notServed")}</p>
  {/each}
  {#if penaltyPlace !== null}<p class="badge">{i18n.t("penalty.place", { p: penaltyPlace })}</p>{/if}
  {#if field?.race && !car.out}
    {@render gap(i18n.t("driver.ahead"), ahead ? ahead.tla || ahead.number : null, i18n.t("driver.leader"), car.gap, trendText(aheadRate, false), (aheadRate ?? 0) >= 0.05 ? "good" : "")}
    {@render gap(i18n.t("driver.behind"), behind ? behind.tla || behind.number : null, i18n.t("driver.last"), behind?.gap ?? null, trendText(behindRate, true), (behindRate ?? 0) >= 0.05 ? "bad" : "")}
  {/if}
  {#if wear && !car.out}
    <div class="line">
      <span class="side">{i18n.t("driver.tyreWear")}</span>
      <span class="wide">{wear.loss === null ? i18n.t("driver.tyreCollecting") : i18n.t("driver.tyreLoss", { s: lossText(wear.loss) })}</span>
      {#if wear.trend === "cliff"}
        <small class="range">{i18n.t("tyres.cliff")} {rateText(wear.trendRate ?? 0)} s</small>
      {:else if wear.trend === "rising"}
        <small class="bad">{i18n.t("tyres.rising", { s: rateText(wear.trendRate ?? 0) })}</small>
      {/if}
    </div>
  {/if}
{/if}

{#if latest.length > 0}
  <div class="latest">
    <h2>{i18n.t("phone.latest")}{#if session.canJump}{` · ${i18n.t("phone.tapToView")}`}{/if}</h2>
    <ul>
      {#each latest as m (m.id)}<MomentRow row={momentRow(m)} />{/each}
    </ul>
  </div>
{/if}

<style>
  .who {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 64px;
    padding-bottom: 10px;
  }
  .who select {
    position: absolute;
    inset: 0;
    width: 100%;
    opacity: 0;
    font-size: 16px;
  }
  .who:focus-within {
    outline: 2px solid var(--focus);
  }
  .pos {
    font: 700 34px var(--font-display);
  }
  .name {
    flex: 1;
    min-width: 0;
  }
  .name b {
    display: block;
    color: var(--team);
    font: 700 16px/1.25 var(--font-display);
    overflow-wrap: anywhere;
  }
  small {
    color: var(--text-soft);
    font-size: 13px;
  }
  .tyre {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    max-width: 76px;
    text-align: center;
  }
  .tyre small {
    font-size: 11px;
  }
  .pick {
    font-size: 16px;
    color: var(--text-soft);
  }
  .badge {
    margin: 0 0 10px;
    padding: 8px 10px;
    border-radius: var(--corner);
    background: var(--panel-raised);
  }
  .badge.bad {
    background: var(--flag-red);
  }
  .line {
    display: grid;
    grid-template-columns: 74px 1fr auto;
    align-items: baseline;
    gap: 2px 10px;
    padding: 11px 0;
    border-top: 1px solid var(--hairline);
    font-variant-numeric: tabular-nums;
  }
  .line b,
  .line strong {
    font-size: 18px;
  }
  .line small {
    grid-column: 2 / -1;
  }
  .line small:empty {
    display: none;
  }
  .side {
    color: var(--text-muted);
    font-size: 13px;
  }
  .wide {
    grid-column: 2 / -1;
    font-weight: 700;
  }
  .line small.good {
    color: var(--good);
  }
  .line small.bad {
    color: var(--bad);
  }
  .line small.range {
    justify-self: start;
    padding: 0 6px;
    border-radius: var(--corner);
    background: var(--alert-yellow);
    color: var(--ink);
    font-weight: 700;
  }
  .latest {
    margin-top: 10px;
  }
  @media (orientation: landscape) {
    .latest {
      display: none;
    }
  }
</style>
