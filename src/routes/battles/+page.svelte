<script lang="ts">
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { penaltiesOf } from "../../lib/penalties";
  import PenaltyTag from "../../lib/PenaltyTag.svelte";
  import { findBattles, isNeutralised, seconds, type Battle, type Field } from "../../lib/race";
  import { readableColour } from "../../lib/rcm";
  import { settings } from "../../lib/settings.svelte";
  import Tyre from "../../lib/Tyre.svelte";
  import { waitingKey } from "../../lib/windowData";
  import { minSize } from "../../lib/windows";

  const MIN = minSize("battles");

  const connected = $derived(live.connection?.kind === "connected");
  const field = $derived(connected ? live.field : null);
  const neutral = $derived(isNeutralised(live.snapshot?.track));

  const penalties = $derived(penaltiesOf(connected ? live.pits : null));
  let battles = $state<Battle[]>([]);
  // Pairs that were fighting last time; not reactive on purpose.
  let running = new Set<string>();

  $effect(() => {
    const data: Field | null = field;
    const rules = settings.value.battle;
    const result = data ? findBattles(data, rules, neutral, running) : { battles: [], running: new Set<string>() };
    running = result.running;
    battles = result.battles;
  });

  const penalised = $derived(battles.some((b) => b.cars.some((c) => penalties.has(c.number))));
  const message = $derived.by(() => {
    const key = waitingKey(live.connection, !!field && field.cars.length > 0);
    if (key) return i18n.t(key);
    if (!field?.race) return i18n.t("panel.raceOnly");
    if (neutral) return i18n.t("battles.neutral");
    return battles.length === 0 ? i18n.t("battles.none") : "";
  });

  const lapText = $derived(
    field?.race && field.lap !== null && field.totalLaps !== null
      ? i18n.t("driver.lap", { lap: field.lap, total: field.totalLaps })
      : "",
  );

  const when = (b: Battle) =>
    b.inLaps === 0 ? i18n.t("battles.now") : b.inLaps === 1 ? i18n.t("battles.inLap") : i18n.t("battles.inLaps", { n: b.inLaps });
</script>

<Panel label="battles" name={i18n.t("window.battles")} min={MIN} right={lapText} scale={[50, 22]}>
  {#if message}
    <p class="empty">{message}</p>
  {:else}
    <table>
      <thead>
        <tr>
          <th>{i18n.t("battles.for")}</th>
          <th class="cars">{i18n.t("battles.cars")}</th>
          <th>{i18n.t("battles.gap")}</th>
          <th>{i18n.t("battles.perLap")}</th>
          <th>{i18n.t("battles.within", { s: seconds(settings.value.battle.nowGap) })}</th>
          <th>{i18n.t("battles.tyres")}</th>
        </tr>
      </thead>
      <tbody>
        {#each battles as b (b.key)}
          <tr class={{ now: b.inLaps === 0 }}>
            <td class="pos">P{b.position}</td>
            <td class="cars">
              {#each b.cars as car, i (car.number)}
                {#if i > 0}<span class="sep">‹</span>{/if}
                <b style="color: {car.colour ? readableColour(car.colour) : 'inherit'}">{car.tla || car.number}</b><PenaltyTag seconds={penalties.get(car.number)} />
              {/each}
            </td>
            <td>{seconds(b.gap)}</td>
            <td>{b.rate === null ? "–" : `${b.rate > 0 ? "−" : "+"}${seconds(Math.abs(b.rate))}`}</td>
            <td><span class="when">{when(b)}</span></td>
            <td class="tyres">
              {#if b.cars.length > 2}
                {i18n.t("battles.train", { n: b.cars.length })}
              {:else}
                {#each b.cars as car (car.number)}
                  <span><Tyre compound={car.compound} />{car.tyreAge ?? ""}</span>
                {/each}
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  <footer>{i18n.t("battles.note")}{#if penalised}{` · ${i18n.t("penalty.legend")}`}{/if}</footer>
</Panel>

<style>
  table {
    width: 100%;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }
  th {
    padding: 0.5em 0.5em 0.2em;
    color: var(--text-muted);
    font-size: var(--size-label);
    font-weight: 500;
    text-align: left;
    text-transform: uppercase;
  }
  td {
    padding: 0.45em 0.5em;
    border-top: 1px solid var(--hairline);
    white-space: nowrap;
  }
  th:first-child,
  td:first-child {
    padding-left: 0.9em;
  }
  .cars {
    width: 40%;
    white-space: normal;
  }
  .pos {
    font-weight: 700;
  }
  .sep {
    margin: 0 0.35em;
    color: var(--text-muted);
  }
  .now .when {
    padding: 0.1em 0.4em;
    border-radius: var(--corner);
    background: var(--alert-yellow);
    color: var(--ink);
    font-weight: 700;
  }
  .tyres span {
    display: inline-flex;
    align-items: center;
    gap: 0.2em;
    margin-right: 0.6em;
  }
  footer {
    margin-top: auto;
    padding: 0.4em 0.9em;
    color: var(--text-muted);
    font-size: var(--size-label);
  }
</style>
