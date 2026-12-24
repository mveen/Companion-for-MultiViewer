<script lang="ts">
  // Where each driver would rejoin if he pitted now: my driver on top, then everyone.
  import { driverName, driverRow } from "../driverName";
  import { i18n } from "../i18n/i18n.svelte";
  import { live } from "../live.svelte";
  import PenaltyTag from "../PenaltyTag.svelte";
  import { seconds } from "../race";
  import { neutralPhase, stopCost } from "../safetyCar";
  import { settings } from "../settings.svelte";
  import { strategyRows, type StrategyRow } from "../strategy";
  import { session } from "./session.svelte";

  const phase = $derived(session.field?.race ? neutralPhase(live.snapshot) : null);
  const loss = $derived(stopCost(live.pits, settings.value, live.circuit, phase).now);
  const rows = $derived(session.field?.race ? strategyRows(session.field, live.pits, loss) : []);
  const mine = $derived(rows.find((r) => r.car.number === session.number && r.rejoin) ?? null);

  function around(r: StrategyRow) {
    const { ahead, behind } = r.rejoin!;
    if (ahead && behind) return i18n.t("driver.between", { a: ahead.tla, b: behind.tla });
    if (ahead) return i18n.t("driver.behindCar", { a: ahead.tla });
    return behind ? i18n.t("driver.aheadOfCar", { b: behind.tla }) : "";
  }
  const lost = (n: number) => (n === 0 ? i18n.t("strategy.losesNone") : n === 1 ? i18n.t("strategy.losesOne") : i18n.t("strategy.losesMany", { n }));
</script>

<h2>{i18n.t("phone.strategy")}</h2>
{#if rows.length === 0}
  <p class="muted">{i18n.t("panel.raceOnly")}</p>
{:else}
  {#if mine}
    <div class="mine">
      <span class="soft">{i18n.t("strategy.ifNow", { tla: mine.car.tla || mine.car.number })}</span>
      <p><strong>P{mine.rejoin!.position}</strong> <span>{around(mine)}</span></p>
      <span class="soft">{lost(mine.lost ?? 0)}</span>
      {#if mine.penalty}<span class="soft">{i18n.t("penalty.included", { s: mine.penalty })}</span>{/if}
      {#if mine.air}<span class="air {mine.air}">{i18n.t(`strategy.air.${mine.air}`)}</span>{/if}
    </div>
  {/if}
  {#if phase}<p class="muted">{i18n.t("strategy.neutralLoss", { s: seconds(loss) })}</p>{/if}
  <ul>
    {#each rows as r (r.car.number)}
      <li class={{ me: r.car.number === session.number }} {...driverRow(r.car.number, r.car.colour)}>
        <span>P{r.car.position}</span>
        <b><span {...driverName(r.car.number, r.car.colour)}>{r.car.tla || r.car.number}</span><PenaltyTag seconds={r.penalty} /></b>
        {#if r.rejoin}
          <span class="to"><span class="soft">→</span> P{r.rejoin.position}</span>
          {#if r.air}<span class="air {r.air}">{i18n.t(`strategy.air.${r.air}`)}</span>{/if}
        {:else}
          <span class="soft none">{i18n.t("strategy.noGap")}</span>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .mine {
    margin-bottom: 14px;
    padding: 12px;
    border-left: 3px solid var(--control-on);
    background: var(--panel-raised);
  }
  .mine p {
    margin: 2px 0;
    font-size: 16px;
  }
  .mine strong {
    font: 700 26px var(--font-display);
  }
  .mine .air {
    float: right;
  }
  .soft {
    color: var(--text-soft);
    font-size: 13px;
  }
  li {
    display: grid;
    grid-template-columns: 38px 52px 1fr auto;
    align-items: center;
    gap: 10px;
    min-height: 42px;
    border-top: 1px solid var(--hairline);
    font-variant-numeric: tabular-nums;
  }
  li.me {
    background: var(--panel-raised);
  }
  .none {
    grid-column: 3 / -1;
  }
  .air {
    padding: 2px 8px;
    border-radius: var(--corner);
    font-size: 12px;
    font-weight: 700;
  }
  .air.free,
  .air.clear {
    background: var(--good-bg);
    color: var(--good-soft);
  }
  .air.close {
    background: var(--doubt-bg);
    color: var(--doubt-soft);
  }
  .air.traffic {
    background: var(--bad-bg);
    color: var(--bad-soft);
  }
</style>
