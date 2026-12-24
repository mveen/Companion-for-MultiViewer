<script lang="ts">
  // Strategy tab of the pit stop board: the gap strip (drag the dashed box
  // between two cars) above a table with every car's rejoin place.
  import { driverName, driverRow } from "../../lib/driverName";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import type { PitBoard } from "../../lib/pits";
  import type { StopCost } from "../../lib/safetyCar";
  import PenaltyTag from "../../lib/PenaltyTag.svelte";
  import PitLossLine from "./PitLossLine.svelte";
  import { seconds, type Field } from "../../lib/race";
  import { readableColour } from "../../lib/rcm";
  import { slotFor, strategyRows, stripCars, type Air } from "../../lib/strategy";
  import Tyre from "../../lib/Tyre.svelte";

  let {
    field,
    board,
    loss,
    vscLoss,
    cost,
    circuit,
    defaultDriver,
    neutral,
    waiting,
  }: {
    field: Field | null;
    board: PitBoard | null;
    /** What a stop costs now (less under a Safety Car or VSC). */
    loss: number;
    /** What a stop would cost under a VSC; null while a Safety Car or VSC is out. */
    vscLoss: number | null;
    cost: StopCost;
    circuit: number | null;
    defaultDriver: string;
    neutral: boolean;
    waiting: string;
  } = $props();

  const LANES = 3;
  /** Chip width and lane height, in em of the window text. */
  const CHIP = 3.4;
  const LANE = 2.4;

  let width = $state(0);
  /** The strip's own width: the geometry of the chips. */
  let stripW = $state(0);
  let em = $state(14);
  let stripEl = $state<HTMLDivElement | null>(null);
  $effect(() => {
    if (stripEl && width) em = parseFloat(getComputedStyle(stripEl).fontSize) || 14;
  });

  const rows = $derived(strategyRows(field, board, loss));
  let picked = $state<string | null>(null);
  const selected = $derived(
    rows.find((r) => r.car.number === picked) ??
      rows.find((r) => r.car.number === defaultDriver) ??
      rows.find((r) => r.rejoin) ??
      null,
  );
  /** Where the dashed box was dragged to, as a gap to the leader; null = where he rejoins now. */
  let target = $state<number | null>(null);
  function choose(number: string) {
    picked = number;
    target = null;
  }

  // ---- Strip geometry ----
  const showStrip = $derived(width >= em * 34);
  const wide = $derived(width >= em * 44);
  const chipPx = $derived(CHIP * em);
  const leaderGaps = $derived(new Map((board?.leaderGaps ?? []).map((g) => [g.number, g.gap])));
  const projected = $derived.by(() => {
    const g = selected ? leaderGaps.get(selected.car.number) : null;
    return typeof g === "number" ? g + loss + (selected?.penalty ?? 0) : null;
  });
  const hasLapped = $derived(rows.some((r) => (leaderGaps.get(r.car.number) ?? null) === null));
  const span = $derived(Math.max(10, projected ?? 0, ...[...leaderGaps.values()].map((g) => g ?? 0)) + 1);
  const pxPerS = $derived(Math.max(0.1, (stripW - chipPx - (hasLapped ? chipPx * 1.3 : 0)) / span));
  const x = (gap: number) => chipPx / 2 + Math.max(0, Math.min(span, gap)) * pxPerS;
  const lappedX = $derived(stripW - chipPx / 2);
  const strip = $derived(stripCars(field, board, (chipPx + 4) / pxPerS, LANES));
  const ticks = $derived.by(() => {
    const step = pxPerS * 10 >= em * 4 ? 10 : pxPerS * 20 >= em * 4 ? 20 : 30;
    const out: number[] = [];
    for (let v = 0; v <= span; v += step) out.push(v);
    return out;
  });
  const ghostGap = $derived(target ?? projected);
  const answer = $derived(
    selected && target !== null ? slotFor(field, board, selected.car.number, loss, target, vscLoss) : null,
  );
  const ghostTop = LANES * LANE + 1.2;
  const height = ghostTop + LANE + 0.2;

  function moveTo(clientX: number) {
    if (!stripEl) return;
    const left = stripEl.getBoundingClientRect().left;
    target = Math.round(Math.max(0, Math.min(span, (clientX - left - chipPx / 2) / pxPerS)) * 10) / 10;
  }
  let dragging = false;
  function down(e: PointerEvent) {
    dragging = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    e.preventDefault();
  }
  function move(e: PointerEvent) {
    if (dragging) moveTo(e.clientX);
  }
  function up() {
    dragging = false;
  }
  function key(e: KeyboardEvent) {
    const base = ghostGap ?? 0;
    if (e.key === "ArrowLeft") target = Math.max(0, Math.round((base - 1) * 10) / 10);
    else if (e.key === "ArrowRight") target = Math.min(span, Math.round((base + 1) * 10) / 10);
    else if (e.key === "Escape" || e.key === "Home") target = null;
    else return;
    e.preventDefault();
  }

  /** The slot heading around the two names, so the names can keep their team colour. */
  function slotParts(): [string, string, string] {
    const [p0 = "", p1 = "", p2 = ""] = i18n.t("strategy.slot", { a: "\u0001", b: "\u0002" }).split(/\u0001|\u0002/);
    return [p0, p1, p2];
  }
  const colour = (c: string) => (c ? readableColour(c) : "inherit");
  const airKey = (a: Air) => `strategy.air.${a}` as const;
  const lostText = (n: number) =>
    n === 0 ? i18n.t("strategy.losesNone") : n === 1 ? i18n.t("strategy.losesOne") : i18n.t("strategy.losesMany", { n });
</script>

{#if rows.length === 0 || !field?.race}
  <p class="empty">{waiting || i18n.t("panel.raceOnly")}</p>
{:else}
  <div class="strategy" data-no-unlock bind:clientWidth={width}>
    {#if showStrip}
      <p class="hint">{i18n.t("strategy.hint")}</p>
      <div class="axis" style="height: 1.2em; width: {stripW}px">
        {#each ticks as v (v)}
          <span style="left: {x(v)}px" class={{ first: v === 0 }}>{v === 0 ? i18n.t("strategy.leader") : `+${v} s`}</span>
        {/each}
      </div>
      <div
        class="strip"
        bind:this={stripEl}
        bind:clientWidth={stripW}
        style="height: {height}em"
        role="presentation"
        onpointermove={move}
        onpointerup={up}
        onpointercancel={up}
      >
        {#each ticks as v (v)}
          <i class="tick" style="left: {x(v)}px"></i>
        {/each}
        {#if answer}
          {const a = $derived(x(answer.front.gap))}
          <i
            class={["slot", { bad: answer.kind === "short" }]}
            style="left: {a}px; width: {Math.max(2, x(answer.back.gap) - a)}px"
          ></i>
        {/if}
        {#each strip as s (s.car.number)}
          <button
            class={["chip", { sel: selected?.car.number === s.car.number }]}
            aria-pressed={selected?.car.number === s.car.number}
            style="left: {s.gap === null ? lappedX : x(s.gap)}px; top: {(1.2 + s.lane * LANE) * em}px; border-bottom-color: {colour(s.car.colour)}"
            onclick={() => choose(s.car.number)}
            title={s.car.name || s.car.tla}
          >
            {#if s.gap === null}<small>{i18n.t("strategy.lapped")}</small>{/if}
            <span>{s.car.tla || s.car.number}</span>
          </button>
        {/each}
        {#if selected && projected !== null && ghostGap !== null}
          {const from = $derived(strip.find((s) => s.car.number === selected.car.number))}
          {#if from && from.gap !== null}
            {const sx = $derived(x(from.gap))}
            {const sy = $derived((1.2 + from.lane * LANE + 2) * em)}
            {const gx = $derived(x(ghostGap))}
            {const gy = $derived((ghostTop + 1) * em)}
            <svg width={stripW} height={height * em} aria-hidden="true">
              <path
                d="M{sx} {sy} C {sx} {gy}, {sx + (gx - sx) * 0.4} {gy}, {gx + (gx >= sx ? -1 : 1) * chipPx * 0.5} {gy}"
                class={{ moved: target !== null }}
              />
            </svg>
          {/if}
          {#if target !== null}
            <i class="real" style="left: {x(projected)}px; top: {ghostTop * em}px"></i>
          {/if}
          <button
            class={["ghost", { moved: target !== null }]}
            style="left: {x(ghostGap)}px; top: {ghostTop * em}px"
            aria-label={i18n.t("strategy.ghost", { tla: selected.car.tla })}
            title={i18n.t("strategy.ghost", { tla: selected.car.tla })}
            onpointerdown={down}
            onkeydown={key}
          >
            <span>{selected.car.tla || selected.car.number}</span>
          </button>
        {/if}
      </div>
    {/if}

    {#if selected}
      <div class="bar">
        <div>
          <h2>{i18n.t("strategy.ifNow", { tla: selected.car.tla || selected.car.number })}</h2>
          {#if selected.rejoin && selected.lost !== null}
            <div>
              <span class="muted">{i18n.t("pits.rejoins")}</span>
              <b class="big">P{selected.rejoin.position}</b>
              <span class="muted">{i18n.t("strategy.from", { p: selected.car.position })},</span>
              <span class={{ good: selected.lost === 0 }}>{lostText(selected.lost)}</span>
            </div>
            <div>
              {#if selected.rejoin.ahead}
                <b {...driverName(selected.rejoin.ahead.number, selected.rejoin.ahead.colour)}>{selected.rejoin.ahead.tla}</b>
                {i18n.t("pits.carAhead", { s: seconds(selected.rejoin.ahead.margin) })}
              {:else}
                <span class="muted">{i18n.t("pits.nobodyAhead")}</span>
              {/if}
              {#if selected.air && selected.air !== "free"}
                <span class="badge {selected.air}">{i18n.t(airKey(selected.air))}</span>
              {/if}
            </div>
            <div>
              {#if selected.rejoin.behind}
                <b {...driverName(selected.rejoin.behind.number, selected.rejoin.behind.colour)}>{selected.rejoin.behind.tla}</b>
                {i18n.t("pits.carBehind", { s: seconds(selected.rejoin.behind.margin) })}
              {:else}
                <span class="muted">{i18n.t("pits.nobodyBehind")}</span>
              {/if}
            </div>
          {:else}
            <p class="muted">{selected.car.inPit ? i18n.t("pits.inPitNow") : i18n.t("pits.noGap")}</p>
          {/if}
          {#if selected.penalty}<small class="warn">{i18n.t("penalty.included", { s: selected.penalty })}</small>{/if}
          {#if neutral}<small class="warn">{i18n.t("strategy.neutralLoss", { s: seconds(loss) })}</small>{/if}
        </div>
        {#if showStrip}<div>
          {#if !answer}
            <h2>{i18n.t("strategy.whatItTakes")}</h2>
            <p class="muted">{i18n.t("strategy.dragHint")}</p>
          {:else}
            {const tla = $derived(selected.car.tla || selected.car.number)}
            {const [p0, p1, p2] = $derived(slotParts())}
            <h2>
              {p0}<span style="color: {colour(answer.front.colour)}">{answer.front.tla}</span>{p1}<span
                style="color: {colour(answer.back.colour)}">{answer.back.tla}</span
              >{p2}
            </h2>
            {#if answer.kind === "short"}
              <div>
                <b class="bad">{i18n.t("strategy.short", { s: seconds(answer.need) })}</b>
                {i18n.t("strategy.mustGain", { tla, s: seconds(answer.need), other: answer.back.tla })}
                {i18n.t("strategy.orLoss", { s: seconds(Math.max(0, answer.maxLoss)) })}
                {#if answer.underVsc !== null && vscLoss !== null}
                  {answer.underVsc ? i18n.t("strategy.underVsc", { s: seconds(vscLoss) }) : i18n.t("strategy.notUnderVsc")}
                {:else}.{/if}
              </div>
              <div class="muted">
                {answer.between < 2
                  ? i18n.t("strategy.noRoom", { s: seconds(answer.between) })
                  : i18n.t("strategy.gapBetween", { s: seconds(answer.between) })}
              </div>
            {:else if answer.kind === "fits"}
              <div class="good">{i18n.t("strategy.fits")}</div>
              <div>
                {i18n.t("strategy.fitsDetail", {
                  s1: seconds(answer.behindFront),
                  a: answer.front.tla,
                  s2: seconds(answer.aheadOfBack),
                  b: answer.back.tla,
                })}
                <span class="badge {answer.behindFront < 1 ? 'traffic' : answer.behindFront < 2 ? 'close' : 'clear'}">
                  {i18n.t(airKey(answer.behindFront < 1 ? "traffic" : answer.behindFront < 2 ? "close" : "clear"))}
                </span>
              </div>
            {:else}
              <div class="good">{i18n.t("strategy.aheadOfBoth")}</div>
              <div>{i18n.t("strategy.spare", { s: seconds(answer.spare), tla: answer.back.tla })}</div>
            {/if}
            <button class="reset" onclick={() => (target = null)}>{i18n.t("strategy.reset")}</button>
          {/if}
        </div>{/if}
      </div>
    {/if}

    <table>
      <thead>
        <tr>
          <th class="num">P</th>
          <th>{i18n.t("pits.driver")}</th>
          <th>{i18n.t("pits.tyres")}</th>
          {#if wide}<th>{i18n.t("strategy.stops")}</th>{/if}
          <th>{i18n.t("strategy.rejoins")}</th>
          {#if wide}<th>{i18n.t("strategy.between")}</th>{/if}
          <th>{i18n.t("strategy.air")}</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as r (r.car.number)}
          <tr class={{ sel: selected?.car.number === r.car.number }} {...driverRow(r.car.number, r.car.colour)} onclick={(e) => choose((e.target as Element).closest<HTMLElement>("[data-driver]")?.dataset.driver ?? r.car.number)}>
            <td class="num muted">{r.car.position}</td>
            <td>
              <button class="pick name" {...driverName(r.car.number, r.car.colour)} aria-pressed={selected?.car.number === r.car.number}>
                {wide ? r.car.name || r.car.tla || r.car.number : r.car.tla || r.car.number}
              </button><PenaltyTag seconds={r.penalty} />
            </td>
            <td>
              <span class="tyre">
                {#if r.car.compound}<Tyre compound={r.car.compound} />{/if}
                {#if r.car.tyreAge !== null}<span class="muted">{r.car.tyreAge}</span>{/if}
              </span>
            </td>
            {#if wide}<td class="muted">{r.stops}</td>{/if}
            <td>
              {#if r.car.inPit}
                <span class="muted">{i18n.t("pits.inLane")}</span>
              {:else if r.rejoin}
                <b>P{r.rejoin.position}</b>
                {#if r.lost}<span class="muted">−{r.lost}</span>{/if}
              {:else}–{/if}
            </td>
            {#if wide}
              <td class="between">
                {#if r.rejoin}
                  {#if r.rejoin.ahead}
                    <span class="muted">{i18n.t("strategy.behindCar")}</span>
                    <b {...driverName(r.rejoin.ahead.number, r.rejoin.ahead.colour)}>{r.rejoin.ahead.tla}</b>
                    {seconds(r.rejoin.ahead.margin)} s
                  {/if}
                  {#if r.rejoin.ahead && r.rejoin.behind}<span class="muted"> · </span>{/if}
                  {#if r.rejoin.behind}
                    <span class="muted">{i18n.t("strategy.aheadOfCar")}</span>
                    <b {...driverName(r.rejoin.behind.number, r.rejoin.behind.colour)}>{r.rejoin.behind.tla}</b>
                    {seconds(r.rejoin.behind.margin)} s
                  {/if}
                {:else if !r.car.inPit}
                  <span class="muted">{i18n.t("strategy.noGap")}</span>
                {/if}
              </td>
            {/if}
            <td>{#if r.air}<span class="badge {r.air}">{i18n.t(airKey(r.air))}</span>{/if}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    <footer>
      <PitLossLine {cost} {circuit} measuredStops={board?.loss.stops ?? 0} />
      <span>{i18n.t("strategy.note")}{showStrip ? "" : ` ${i18n.t("strategy.tableHint")}`}</span>
    </footer>
  </div>
{/if}

<style>
  .strategy {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 0.8em 0.4em;
    cursor: default;
  }
  .hint {
    margin: 0 0 0.3em;
    color: var(--text-muted);
    font-size: var(--size-label);
  }
  .axis {
    position: relative;
    color: var(--text-muted);
    font-size: var(--size-label);
  }
  .axis span {
    position: absolute;
    transform: translateX(-50%);
    white-space: nowrap;
  }
  .axis span.first {
    transform: none;
    margin-left: -1.6em;
  }
  .strip {
    position: relative;
    border-top: 1px solid var(--hairline);
    border-bottom: 1px solid var(--hairline);
    user-select: none;
    touch-action: none;
  }
  .tick {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 1px;
    background: var(--hairline);
  }
  .slot {
    position: absolute;
    top: 0;
    bottom: 0;
    background: color-mix(in srgb, var(--good) 10%, transparent);
    border-left: 1px solid var(--good);
    border-right: 1px solid var(--good);
  }
  .slot.bad {
    background: color-mix(in srgb, var(--flag-red) 12%, transparent);
    border-color: var(--flag-red);
  }
  button {
    font: inherit;
    color: inherit;
    cursor: pointer;
  }
  button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
  .chip,
  .ghost,
  .real {
    position: absolute;
    width: 3.4em;
    height: 2em;
    transform: translateX(-50%);
    box-sizing: border-box;
  }
  .chip {
    z-index: 1;
    padding: 0;
    border: 0;
    border-bottom: 0.16em solid;
    border-radius: var(--corner);
    background: var(--panel-raised);
    font-family: var(--font-display);
    font-weight: 700;
  }
  /* The size of the chip itself is in em of the window, as the script counts. */
  .chip span,
  .ghost span {
    font-size: var(--size-label);
  }
  .chip small {
    position: absolute;
    top: -1.2em;
    left: 50%;
    transform: translateX(-50%);
    font-family: var(--font-ui);
    font-weight: 400;
    font-size: var(--size-label);
    color: var(--text-muted);
  }
  .chip.sel {
    outline: 2px solid var(--alert-yellow);
  }
  .ghost {
    z-index: 2;
    padding: 0;
    border: 2px dashed var(--alert-yellow);
    background: color-mix(in srgb, var(--alert-yellow) 8%, transparent);
    color: var(--alert-yellow);
    font-family: var(--font-display);
    font-weight: 700;
    cursor: grab;
    touch-action: none;
  }
  .ghost.moved {
    border-color: var(--text);
    color: var(--text);
    background: color-mix(in srgb, var(--text) 8%, transparent);
  }
  .real {
    width: 3.4em;
    height: 2em;
    border: 2px dashed var(--alert-yellow);
    opacity: 0.45;
  }
  svg {
    position: absolute;
    left: 0;
    top: 0;
    pointer-events: none;
    overflow: visible;
  }
  path {
    fill: none;
    stroke: var(--alert-yellow);
    stroke-width: 1.5;
    stroke-dasharray: 4 3;
  }
  path.moved {
    stroke: var(--text);
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4em 1.6em;
    margin: 0.6em 0 0.2em;
    padding: 0.6em 0.9em;
    background: var(--panel-raised);
  }
  .bar > div {
    flex: 1 1 16em;
    display: flex;
    flex-direction: column;
    gap: 0.2em;
  }
  .bar p {
    margin: 0;
  }
  h2 {
    margin: 0 0 0.1em;
    font-size: var(--size-label);
    font-weight: 500;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .big {
    font-family: var(--font-display);
    font-size: 1.3em;
  }
  .reset {
    align-self: flex-start;
    margin-top: 0.3em;
    padding: 0.2em 0.6em;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: transparent;
    font-size: var(--size-small);
  }
  table {
    width: 100%;
    margin-top: 0.4em;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }
  th {
    padding: 0.4em 0.5em 0.2em;
    color: var(--text-muted);
    font-size: var(--size-label);
    font-weight: 500;
    text-align: left;
    text-transform: uppercase;
  }
  td {
    padding: 0.3em 0.5em;
    border-top: 1px solid var(--hairline);
    white-space: nowrap;
  }
  tbody tr {
    cursor: pointer;
  }
  tr.sel td {
    background: var(--panel-raised);
  }
  tr.sel td:first-child {
    box-shadow: inset 3px 0 0 var(--alert-yellow);
  }
  .num {
    width: 2em;
    text-align: right;
  }
  /* Looks like the name it is; the click itself is handled by the row. */
  .pick {
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
  }
  .name {
    font-family: var(--font-display);
    font-weight: 700;
  }
  .tyre {
    display: inline-flex;
    vertical-align: middle;
    align-items: center;
    gap: 0.35em;
  }
  .between {
    font-size: var(--size-small);
  }
  .badge {
    display: inline-block;
    padding: 0.1em 0.5em;
    border: 1px solid;
    border-radius: var(--corner);
    font-size: var(--size-label);
    font-weight: 700;
  }
  .badge.traffic {
    background: var(--alert-yellow);
    border-color: var(--alert-yellow);
    color: var(--ink);
  }
  .badge.close {
    color: var(--alert-yellow);
  }
  .badge.clear {
    color: var(--good);
  }
  .badge.free {
    background: var(--flag-green);
    border-color: var(--flag-green);
    color: var(--ink);
  }
  .muted {
    color: var(--text-muted);
    font-weight: 400;
  }
  .good {
    color: var(--good);
  }
  .bad {
    color: var(--bad);
  }
  .warn {
    color: var(--alert-yellow);
  }
  .empty {
    margin: 1em;
    color: var(--text-muted);
  }
  footer {
    display: flex;
    flex-direction: column;
    gap: 0.3em;
    padding: 0.5em 0 0.2em;
    color: var(--text-muted);
    font-size: var(--size-label);
  }
</style>
