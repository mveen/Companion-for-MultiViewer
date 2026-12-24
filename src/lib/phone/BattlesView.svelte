<script lang="ts">
  import { i18n } from "../i18n/i18n.svelte";
  import { live } from "../live.svelte";
  import { penaltiesOf } from "../penalties";
  import PenaltyTag from "../PenaltyTag.svelte";
  import { findBattles, isNeutralised, seconds, type Battle } from "../race";
  import { readableColour } from "../rcm";
  import { settings } from "../settings.svelte";
  import { session } from "./session.svelte";

  const neutral = $derived(isNeutralised(live.snapshot?.track));
  const penalties = $derived(penaltiesOf(live.pits));
  let battles = $state.raw<Battle[]>([]);
  // Pairs that were fighting last time; not reactive on purpose (as in the battles window).
  let running = new Set<string>();
  $effect(() => {
    const field = session.field;
    const result = field ? findBattles(field, settings.value.battle, neutral, running) : { battles: [], running: new Set<string>() };
    running = result.running;
    battles = result.battles;
  });

  const message = $derived(
    !session.field?.race ? i18n.t("panel.raceOnly") : neutral ? i18n.t("battles.neutral") : battles.length === 0 ? i18n.t("battles.none") : "",
  );
  const when = (b: Battle) => (b.inLaps === 0 ? i18n.t("battles.now") : b.inLaps === 1 ? i18n.t("battles.inLap") : i18n.t("battles.inLaps", { n: b.inLaps }));
</script>

<h2>{i18n.t("window.battles")}</h2>
{#if message}
  <p class="muted">{message}</p>
{:else}
  <ul>
    {#each battles as b (b.key)}
      <li class={{ now: b.inLaps === 0 }}>
        <span class="pos">P{b.position}</span>
        <span class="cars">
          {#each b.cars as car, i (car.number)}{#if i > 0}<span class="sep">‹</span>{/if}<b style="color: {car.colour ? readableColour(car.colour) : 'inherit'}">{car.tla || car.number}</b><PenaltyTag seconds={penalties.get(car.number)} />{/each}
        </span>
        <span class="gap">{seconds(b.gap)}</span>
        <span class="when">{when(b)}</span>
      </li>
    {/each}
  </ul>
{/if}

<style>
  li {
    display: grid;
    grid-template-columns: 38px 1fr auto auto;
    align-items: center;
    gap: 10px;
    min-height: 48px;
    border-top: 1px solid var(--hairline);
    font-variant-numeric: tabular-nums;
  }
  .sep {
    margin: 0 5px;
    color: var(--text-muted);
  }
  .when {
    padding: 2px 8px;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: var(--panel-raised);
    font-size: 12px;
    font-weight: 700;
  }
  .now .when {
    border-color: var(--alert-yellow);
    background: var(--alert-yellow);
    color: var(--ink);
  }
</style>
