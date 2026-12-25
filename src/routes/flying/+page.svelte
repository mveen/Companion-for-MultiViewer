<script lang="ts">
  import { driverName, driverRow } from "../../lib/driverName";
  import { buildFlying, estimated, type FlyingRow } from "../../lib/flying";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import LapBar from "../../lib/LapBar.svelte";
  import LapClock from "../../lib/LapClock.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { lapTime, signed } from "../../lib/quali";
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
    if (time) parts.push(i18n.t("quali.left", { time }));
    if (flying?.through) parts.push(i18n.t("quali.through", { n: flying.through }));
    if (flying && flying.pole !== null) parts.push(i18n.t("potential.poleNow", { time: lapTime(flying.pole) }));
    return parts.join(" · ");
  });
  const outLap = $derived(flying && flying.outLap.length > 0 ? i18n.t("flying.outLap", { names: flying.outLap.map((c) => c.name).join(" · ") }) : "");

  const compound = (row: FlyingRow) => live.field?.cars.find((c) => c.number === row.car.number)?.compound ?? "";

  function marginText(margin: number): string {
    const n = Math.abs(margin).toFixed(3);
    if (flying?.through) return i18n.t(margin < 0 ? "flying.short" : "flying.inside", { n });
    return i18n.t(margin < 0 ? "flying.slower" : "flying.faster", { n });
  }

  /** Under the difference: where a finished lap came from, a warning, or the expected time. */
  function detail(row: FlyingRow): string {
    if (row.finished) return row.from === null ? "" : i18n.t("flying.was", { p: row.from });
    if (row.time !== null) return lapTime(row.time);
    return row.done === 0 ? i18n.t("flying.afterS1") : "";
  }
</script>

{#snippet estimate(seconds: number)}
  {const shown = $derived(estimated(seconds))}
  <span class="diff {shown.tone}">{shown.text}</span>
{/snippet}

<Panel label="flying" name={title} min={MIN} {right} scale={[62, 22]}>
  {#if message || !flying}
    <p class="empty">{message}</p>
  {:else}
    <div class="fit">
      <table>
        <thead>
          <tr>
            <th class="driver">{i18n.t("quali.driver")}</th>
            {#each [1, 2, 3] as n (n)}<th class="sector">{i18n.t("quali.sector", { n })}</th>{/each}
            <th class="lap">{i18n.t("flying.lap")}</th>
            <th class="place">{i18n.t("flying.expected")}</th>
            <th class="margin">{i18n.t(flying.through ? "quali.cutoffNoTime" : "flying.pole")}</th>
          </tr>
        </thead>
        <tbody>
          {#each flying.rows as row (row.car.number)}
            {const tyre = $derived(compound(row))}
            <tr {...driverRow(row.car.number, row.car.colour)}>
              <td class="driver">
                <b {...driverName(row.car.number, row.car.colour)}>{row.car.name}</b>
                <div class="under">P{row.car.position}{#if tyre}<Tyre compound={tyre} />{/if}</div>
              </td>
              {#each row.sectors as sector, i (i)}
                <td class="sector">
                  <div class="times">
                    {#if sector.time !== null}
                      <b class={sector.tone}>{lapTime(sector.time)}</b>
                      {#if sector.diff !== null}<span class="diff {sector.tone}">{signed(sector.diff)}</span>{/if}
                    {:else if sector.running !== null}
                      {@render estimate(sector.running)}
                    {:else}
                      <span class="muted">{!row.finished && row.done === i ? i18n.t("flying.here") : "–"}</span>
                    {/if}
                  </div>
                  <LapBar sectors={[sector]} />
                </td>
              {/each}
              <td class="lap">
                {#if row.finished}{row.time === null ? "–" : lapTime(row.time)}
                {:else if row.car.lapMs !== null}<LapClock lapMs={row.car.lapMs} paused={quali?.paused === true} />{/if}
                {#if row.total !== null}<div>{@render estimate(row.total)}</div>{/if}
              </td>
              <td class="place">
                <span class={["chip", { good: row.good, bad: row.place !== null && !row.good }]}
                  >{row.place === null ? "P?" : row.finished ? i18n.t("flying.nowPlace", { p: row.place }) : `P${row.place}`}</span
                >
              </td>
              <td class="margin">
                {#if row.margin !== null}<b class={row.margin < 0 ? "out" : "in"}>{marginText(row.margin)}</b>{/if}
                {#if row.atRisk}<b class="risk">{i18n.t("quali.atRisk")}</b>{/if}
                {#if detail(row) && !(row.atRisk && row.margin !== null)}<div class="under">{detail(row)}</div>{/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#if outLap}<p class="out-lap">{outLap}</p>{/if}
  {#if !message}<footer>{i18n.t("flying.note")}</footer>{/if}
</Panel>

<style>
  /* A narrower window drops the running lap time first, then puts the difference under the sector time. */
  .fit {
    container-type: inline-size;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
    --bar-height: 0.6em;
  }
  th {
    padding: 0.5em 0.5em 0.2em;
    color: var(--text-muted);
    font-size: var(--size-label);
    font-weight: 500;
    text-align: left;
    text-transform: uppercase;
    white-space: nowrap;
  }
  td {
    padding: 0.5em;
    border-top: 1px solid var(--hairline);
    white-space: nowrap;
  }
  th:first-child,
  td:first-child {
    padding-left: 0.9em;
  }
  .driver b {
    font-family: var(--font-display);
    font-weight: 700;
  }
  .sector {
    width: 20%;
  }
  .times {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 0.4em;
    /* The bars stay level when there is only a small difference. */
    min-height: 1.5em;
    margin-bottom: 0.35em;
  }
  .diff {
    font-size: var(--size-small);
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
  .muted {
    color: var(--text-muted);
  }
  .lap {
    text-align: right;
  }
  td.lap {
    font-weight: 700;
  }
  .place {
    text-align: center;
  }
  .chip {
    padding: 0.2em 0.5em;
    border-radius: var(--corner);
    background: var(--panel-raised);
    color: var(--text-soft);
    font-weight: 700;
  }
  .chip.good {
    background: var(--good);
    color: var(--ink);
  }
  .chip.bad {
    background: var(--bad-bg);
    color: var(--bad-soft);
  }
  .margin b {
    display: block;
    font-size: var(--size-small);
  }
  .in {
    color: var(--good);
  }
  .out {
    color: var(--red-text);
  }
  .risk {
    color: var(--alert-yellow);
  }
  .under {
    display: flex;
    align-items: center;
    gap: 0.5em;
    margin-top: 0.2em;
    color: var(--text-muted);
    font-size: var(--size-small);
  }
  .out-lap {
    margin: 0;
    padding: 0.5em 0.9em;
    border-top: 1px solid var(--hairline);
    color: var(--text-muted);
    font-size: var(--size-small);
  }
  footer {
    margin-top: auto;
    padding: 0.4em 0.9em;
    color: var(--text-muted);
    font-size: var(--size-label);
  }
  @container (max-width: 57em) {
    .lap {
      display: none;
    }
  }
  @container (max-width: 50em) {
    .times {
      flex-direction: column;
      gap: 0;
    }
  }
</style>
