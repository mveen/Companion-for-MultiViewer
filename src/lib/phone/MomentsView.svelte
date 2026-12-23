<script lang="ts">
  import { i18n } from "../i18n/i18n.svelte";
  import { live } from "../live.svelte";
  import { missedRows, summarise, summaryLine, placeChanges, titleLine } from "../missed";
  import { filterMoments, MOMENT_FILTERS, type MomentFilter } from "../race";
  import { settings } from "../settings.svelte";
  import { momentRow } from "./moments";
  import MomentRow from "./MomentRow.svelte";
  import { session } from "./session.svelte";

  let { filter = $bindable() }: { filter: MomentFilter | "missed" } = $props();

  const back = $derived(live.away.state === "back");
  // A new session or a restart of Companion clears what you missed.
  const shown = $derived(filter === "missed" && !back ? "all" : filter);
  const missed = $derived(shown === "missed" ? missedRows(live.away) : []);
  const mine = $derived([...new Set([...settings.value.drivers.filter(Boolean), session.number])]);
  const rows = $derived(shown === "missed" ? missed : filterMoments(live.moments, shown, mine).map(momentRow));
  const summary = $derived(shown === "missed" ? summarise(live.away, missed) : null);
</script>

<h2>{i18n.t("window.moments")}</h2>
<div class="chips">
  {#each MOMENT_FILTERS as f (f)}
    <button aria-pressed={shown === f} onclick={() => (filter = f)}>{i18n.t(`moments.${f}`)}</button>
  {/each}
  {#if back}<button aria-pressed={shown === "missed"} onclick={() => (filter = "missed")}>{i18n.t("moments.missed")}</button>{/if}
</div>
{#if summary}
  <p class="summary">
    <b>{titleLine(live.away, summary, i18n.t)}</b><br />
    {summaryLine(summary, placeChanges(live.away, missed).gained, i18n.t)}
  </p>
{/if}
{#if live.sync?.live && session.video}<p class="muted">{i18n.t("moments.live")}</p>{/if}
{#if rows.length === 0}
  {#if !summary}<p class="muted">{i18n.t("moments.empty")}</p>{/if}
{:else}
  <ul>
    {#each rows as r (r.id)}<MomentRow row={r} />{/each}
  </ul>
{/if}

<style>
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 12px;
  }
  .chips button {
    min-width: 48px;
    min-height: 48px;
    padding: 0 14px;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: var(--panel-raised);
    color: var(--text-soft);
    font: inherit;
    font-size: 13px;
  }
  .chips button[aria-pressed="true"] {
    border-color: var(--control-on);
    background: var(--message-blue);
    color: var(--text);
  }
  .summary {
    margin: 0 0 12px;
    color: var(--text-soft);
  }
</style>
