<script lang="ts">
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import type { Circuit } from "./circuits";
  import { barHeight, intensity, viewAt } from "./outlook";
  import type { OutlookState } from "./outlookFeed";

  type Props = { data: OutlookState; circuit: Circuit; now: number; compact: boolean };
  const { data, circuit, now, compact }: Props = $props();

  /** After this long without fresh data the strip says how old it is. */
  const OLD_MS = 30 * 60_000;

  const view = $derived(data.outlook ? viewAt(data.outlook, now) : null);
  const old = $derived(data.fetchedAt !== null && now - data.fetchedAt > OLD_MS);

  const clock = (seconds: number) =>
    new Date(seconds * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });

  const summary = $derived.by(() => {
    if (!view) return i18n.t(data.failed || data.outlook ? "outlook.unavailable" : "outlook.loading");
    if (view.raining) return i18n.t("outlook.rainNow");
    if (view.rainFrom !== null) return i18n.t("outlook.rainFrom", { time: clock(view.rainFrom) });
    if (view.incomplete) return i18n.t("outlook.gaps");
    return i18n.t("outlook.dry", { time: clock(view.until) });
  });

  const detail = $derived.by(() => {
    if (old && data.fetchedAt !== null) return i18n.t("outlook.old", { time: clock(data.fetchedAt / 1000) });
    const { km, quarters } = circuit.forecast;
    if (km === null || data.outlook?.fallback) return i18n.t("outlook.global");
    return i18n.t(quarters ? "outlook.quarters" : "outlook.hourly", { km });
  });
</script>

<section class="outlook">
  <div class="head">
    <strong class:wet={view !== null && view.rainFrom !== null}>{summary}</strong>
    {#if view && compact && view.chance !== null}
      <span>{i18n.t("outlook.chance", { n: view.chance })}</span>
    {/if}
  </div>
  <!-- Keeps its height while loading or without data: the map above must not jump. -->
  {#if !compact}
    <div class="chart">
      {#if view}
        <div class="bars" aria-hidden="true">
          {#each view.slots as slot (slot.end)}
            <i class:gap={slot.value === null} class:mark={slot.end % 3600 === 0}>
              {#if slot.value !== null}
                <b class={intensity(slot.value)} style="height: {barHeight(slot.value) * 100}%"></b>
              {/if}
            </i>
          {/each}
        </div>
        <div class="chances">
          {#each view.hours as hour, i (i)}
            <span style="flex-grow: {hour.slots}">{hour.chance !== null ? `${hour.chance}%` : ""}</span>
          {/each}
        </div>
        <div class="axis">
          <span>{clock(view.from)}</span>
          <span class="what">{i18n.t("outlook.perHour")}</span>
          <span>{clock(view.until)}</span>
        </div>
      {/if}
    </div>
  {/if}
  <div class="detail" class:warn={old}>{i18n.t("outlook.title")} · {detail}</div>
</section>

<style>
  .outlook {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 8px 10px 6px 12px;
    background: var(--panel-raised);
  }
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    white-space: nowrap;
  }
  strong {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 12px;
    font-weight: 700;
    text-transform: uppercase;
  }
  .chart {
    display: flex;
    flex-direction: column;
    gap: 3px;
    height: 60px;
  }
  strong.wet {
    color: var(--alert-yellow);
  }
  .head span {
    font-size: 11px;
    color: var(--text-muted);
  }
  .bars {
    flex: none;
    display: flex;
    gap: 2px;
    height: 26px;
  }
  .bars i {
    position: relative;
    flex: 1;
    display: flex;
    align-items: flex-end;
    border-bottom: 2px solid var(--hairline);
    background: var(--panel);
  }
  /* A clock hour ends after this quarter. */
  .bars i.mark:not(:last-child) {
    margin-right: 3px;
  }
  .bars i.gap {
    border-bottom-style: dotted;
    background: none;
  }
  .bars b {
    width: 100%;
    border-radius: 0;
  }
  .bars b.light {
    background: #7dd3fc;
  }
  .bars b.moderate {
    background: #2583eb;
  }
  .bars b.heavy {
    background: #facc15;
  }
  .chances,
  .axis {
    display: flex;
    gap: 2px;
    font-size: 10px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .chances span {
    flex-basis: 0;
    min-width: 0;
    display: flex;
    justify-content: center;
  }
  .chances {
    height: 13px;
    line-height: 13px;
    font-weight: 700;
    text-align: center;
  }
  .axis {
    line-height: 13px;
    justify-content: space-between;
    color: var(--text-muted);
  }
  .axis .what {
    text-transform: uppercase;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .detail {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 10px;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .detail.warn {
    color: var(--alert-yellow);
  }
</style>
