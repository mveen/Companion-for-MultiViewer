<script lang="ts">
  // While you are away from the screen: large enough to read from the kitchen worktop.
  import { formatClock } from "../i18n/format";
  import { i18n } from "../i18n/i18n.svelte";
  import { live } from "../live.svelte";
  import { missedCounts, NO_AWAY, summarise } from "../missed";
  import { readableColour } from "../rcm";
  import { trackTone } from "../tone";
  import { link } from "./link.svelte";
  import { missedSoFar } from "./moments";
  import { session } from "./session.svelte";

  let { onback }: { onback: () => void } = $props();

  const track = $derived(live.snapshot?.track ?? "unknown");
  const lap = $derived(session.field?.lap ?? null);
  const rows = $derived(missedSoFar(live.away, live.moments, live.pits?.stops ?? [], lap));
  const counts = $derived(missedCounts(summarise(NO_AWAY, rows), i18n.t));
  const car = $derived(session.car);
  const was = $derived(live.away.before.find((p) => p.number === session.number)?.position ?? null);
  const gained = $derived(car && was !== null ? was - car.position : 0);
  const since = $derived(
    live.away.sinceLap !== null
      ? i18n.t("moments.awaySince", { lap: live.away.sinceLap })
      : i18n.t("moments.awaySinceTime", { time: formatClock(live.away.markedAt ?? Date.now(), i18n.locale) }),
  );

  async function back() {
    if (await link.act({ do: "away" })) onback();
  }
</script>

<div class="away">
  <div class="band {trackTone(track)}">
    {#if lap !== null}<span>{i18n.t("raceControl.lap", { lap })}</span>{/if}
    <strong>{i18n.t(`track.${track}`)}</strong>
  </div>
  <div class="rest">
    {#if car}
      <div class="driver">
        <strong>{car.out ? "–" : `P${car.position}`}</strong>
        <span>
          <b style="color: {car.colour ? readableColour(car.colour) : 'inherit'}">{car.tla || car.number}</b>
          {#if car.out}<small class="bad">{i18n.t("driver.out")}</small>
          {:else if gained !== 0}<small class={gained > 0 ? "good" : "bad"}>{gained > 0 ? "▲" : "▼"} {Math.abs(gained)}</small>{/if}
        </span>
      </div>
    {/if}
    <div>
      <h2>{since}</h2>
      {#each counts as line (line)}<p>{line}</p>{:else}<p class="soft">{i18n.t("missed.quiet")}</p>{/each}
    </div>
  </div>
  <button class="big" disabled={link.busy === "away"} onclick={back}>
    <b>{i18n.t("moments.imBack")}</b>
    <span>{i18n.t("phone.showMissed")}</span>
  </button>
</div>

<style>
  .away {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .band {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 20px 22px;
    background: var(--panel-raised);
    font-weight: 700;
  }
  .band strong {
    font: 700 clamp(28px, 10vw, 44px) / 1.1 var(--font-display);
    text-transform: uppercase;
    overflow-wrap: anywhere;
  }
  .band.yellow,
  .band.orange {
    background: var(--flag-yellow);
    color: var(--ink);
  }
  .band.red {
    background: var(--flag-red);
  }
  .rest {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 24px;
    padding: 22px;
  }
  .driver {
    display: flex;
    align-items: center;
    gap: 18px;
  }
  .driver > strong {
    font: 700 64px/1 var(--font-display);
  }
  .driver b {
    display: block;
    font: 700 24px var(--font-display);
  }
  .driver small {
    font-size: 18px;
  }
  .good {
    color: var(--good);
  }
  .bad {
    color: var(--bad);
  }
  .rest p {
    margin: 0 0 6px;
    font-size: 22px;
  }
  .soft {
    color: var(--text-soft);
  }
  .big {
    margin: 0 22px 22px;
    min-height: 84px;
    border: 1px solid var(--control-on);
    border-radius: var(--corner);
    background: var(--message-blue);
    color: var(--text);
    font: inherit;
  }
  .big b {
    display: block;
    font-size: 20px;
  }
  @media (orientation: landscape) {
    .band {
      flex-direction: row;
      align-items: baseline;
      gap: 18px;
      padding: 12px 22px;
    }
    .band strong {
      font-size: 30px;
    }
    .rest {
      flex-direction: row;
      gap: 48px;
      padding: 16px 22px;
    }
    .big {
      margin-bottom: 14px;
      min-height: 64px;
    }
  }
</style>
