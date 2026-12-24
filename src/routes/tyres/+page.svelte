<script lang="ts">
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { readableColour } from "../../lib/rcm";
  import { settings } from "../../lib/settings.svelte";
  import Tyre from "../../lib/Tyre.svelte";
  import { lossText, rateText, sparkPath, type TyreRow } from "../../lib/tyres";
  import { waitingKey } from "../../lib/windowData";
  import { minSize } from "../../lib/windows";

  const MIN = minSize("tyres");
  const SPARK = { width: 96, height: 22 };

  const connected = $derived(live.connection?.kind === "connected");
  const board = $derived(connected ? live.tyres : null);
  const rows = $derived(board?.rows ?? []);

  const showRule = $derived(board?.rule === true && settings.value.tyresShowRule);

  const waiting = $derived.by(() => {
    const key = waitingKey(live.connection, rows.length > 0);
    return key ? i18n.t(key) : "";
  });

  const lapText = $derived(
    board?.lap != null && board.totalLaps != null ? i18n.t("driver.lap", { lap: board.lap, total: board.totalLaps }) : "",
  );

  function trendText(r: TyreRow): string {
    switch (r.trend) {
      case "collecting":
        return i18n.t("tyres.collecting", { n: r.cleanLaps });
      case "steady":
        return i18n.t("tyres.steady");
      case "rising":
        return i18n.t("tyres.rising", { s: rateText(r.trendRate ?? 0) });
      case "cliff":
        return i18n.t("tyres.cliffRate", { s: rateText(r.trendRate ?? 0) });
    }
  }

  const colour = (c: string) => (c ? readableColour(c) : "inherit");
</script>

<Panel label="tyres" name={i18n.t("window.tyres")} min={MIN} right={lapText} scale={[46, 20]} interactive>
  {#if waiting}
    <p class="empty">{waiting}</p>
  {:else}
    <div class="scroll" data-no-unlock>
      <table>
        <thead>
          <tr>
            <th>{i18n.t("tyres.pos")}</th>
            <th>{i18n.t("tyres.driver")}</th>
            <th>{i18n.t("tyres.tyre")}</th>
            <th>{i18n.t("tyres.loss")}</th>
            <th>{i18n.t("tyres.stint")}</th>
            <th>{i18n.t("tyres.trend")}</th>
            {#if showRule}<th>{i18n.t("tyres.rule")}</th>{/if}
          </tr>
        </thead>
        <tbody>
          {#each rows as r (r.number)}
            {const spark = $derived(sparkPath(r.points, SPARK.width, SPARK.height))}
            <tr class={{ cliff: r.trend === "cliff" }}>
              <td class="muted">{r.position}</td>
              <td><b class="name" style="color: {colour(r.colour)}" title={r.name}>{r.tla || r.number}</b></td>
              <td>
                <span class="tyre">
                  {#if r.compound}<Tyre compound={r.compound} />{/if}
                  <span class="muted">{r.age ?? ""}{r.new === false ? ` · ${i18n.t("tyres.used")}` : ""}</span>
                </span>
              </td>
              <td class="loss">{r.loss === null ? "–" : lossText(r.loss)}</td>
              <td>
                {#if spark.dots.length > 1}
                  <svg width={SPARK.width} height={SPARK.height} viewBox="0 0 {SPARK.width} {SPARK.height}" aria-hidden="true">
                    <path d={spark.d} />
                    {#each spark.dots as p, i (i)}
                      <circle cx={p.x} cy={p.y} r="2" class={{ hot: p.cliff, traffic: p.traffic }} />
                    {/each}
                  </svg>
                {/if}
              </td>
              <td class="trend {r.trend}">
                {#if r.trend === "cliff"}<span class="tag">{i18n.t("tyres.cliff")}</span>{/if}
                {trendText(r)}
              </td>
              {#if showRule}
                <td class="rule {r.rule ?? ''}">
                  {#if r.rule === "done"}✓ {i18n.t("tyres.ruleDone")}{:else if r.rule === "needed"}{i18n.t("tyres.ruleNeeded")}{:else if r.rule === "wet"}{i18n.t("tyres.ruleWet")}{/if}
                </td>
              {/if}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <footer>{i18n.t("tyres.note", { s: (board?.fuelPerLap ?? 0).toFixed(2) })}</footer>
  {/if}
</Panel>

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    cursor: default;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }
  th {
    position: sticky;
    top: 0;
    padding: 0.4em 0.5em 0.2em;
    background: var(--panel);
    color: var(--text-muted);
    font-size: var(--size-label);
    font-weight: 500;
    text-align: left;
    text-transform: uppercase;
    white-space: nowrap;
  }
  td {
    padding: 0.3em 0.5em;
    border-top: 1px solid var(--hairline);
    white-space: nowrap;
    vertical-align: middle;
  }
  th:first-child,
  td:first-child {
    padding-left: 0.9em;
  }
  tr.cliff td {
    background: var(--panel-raised);
  }
  tr.cliff td:first-child {
    box-shadow: inset 3px 0 0 var(--alert-yellow);
  }
  .name {
    font-family: var(--font-display);
    font-weight: 700;
  }
  .tyre {
    display: inline-flex;
    align-items: center;
    gap: 0.4em;
  }
  .loss {
    font-weight: 700;
  }
  .muted {
    color: var(--text-muted);
    font-weight: 400;
  }
  svg {
    display: block;
    overflow: visible;
  }
  path {
    fill: none;
    stroke: #5b5d78;
    stroke-width: 1.5;
  }
  circle {
    fill: var(--text-soft);
  }
  circle.traffic {
    fill: var(--text-muted);
    opacity: 0.6;
  }
  circle.hot {
    /* Larger too: the colour alone does not tell it apart. */
    r: 3px;
    fill: var(--alert-yellow);
  }
  .trend.steady {
    color: var(--good);
  }
  .trend.rising {
    color: var(--bad);
  }
  .trend.collecting {
    color: var(--text-muted);
  }
  .trend.cliff {
    color: var(--text-soft);
    font-size: var(--size-small);
  }
  .tag {
    display: inline-block;
    margin-right: 0.4em;
    padding: 0.1em 0.45em;
    border-radius: var(--corner);
    background: var(--alert-yellow);
    color: var(--ink);
    font-weight: 700;
  }
  .rule {
    font-size: var(--size-small);
    color: var(--text-muted);
  }
  .rule.done {
    color: var(--good);
  }
  footer {
    flex: none;
    margin-top: auto;
    padding: 0.4em 0.9em;
    color: var(--text-muted);
    font-size: var(--size-label);
    white-space: normal;
  }
</style>
