<script lang="ts">
  // One moment on the phone: tap it to see it on all screens.
  import { clickedOf, driverRow } from "../driverName";
  import { formatClock } from "../i18n/format";
  import { i18n } from "../i18n/i18n.svelte";
  import { rowDrivers, rowSegments, type MissedRow } from "../missed";
  import { readableColour } from "../rcm";
  import { session } from "./session.svelte";

  let { row }: { row: MissedRow } = $props();
  const lit = $derived(clickedOf(rowDrivers(row)));
</script>

<li {...driverRow(lit?.number, lit?.colour)}>
  <button disabled={!session.canJump} onclick={() => session.jump(row.at)}>
    <span class="time">{row.lap !== null ? i18n.t("raceControl.lap", { lap: row.lap }) : formatClock(row.at, i18n.locale)}</span>
    <span class="what">
      <span class="tag {row.tag}">{i18n.t(`tag.${row.tag}`)}</span>
      <span>
        {#each rowSegments(row, i18n.t) as s, i (i)}<span style={s.colour ? `color: ${readableColour(s.colour)}; font-weight: 700` : ""}>{s.text}</span>{/each}
      </span>
    </span>
    {#if session.canJump}<span class="play" aria-hidden="true">▶</span>{/if}
  </button>
</li>

<style>
  li {
    border-top: 1px solid var(--hairline);
    list-style: none;
  }
  button {
    display: grid;
    grid-template-columns: 74px 1fr auto;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 56px;
    padding: 10px 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  button:active {
    background: var(--panel-raised);
  }
  .time,
  .play {
    color: var(--text-muted);
    font-size: 13px;
  }
  .what {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .tag {
    padding: 0 6px;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: var(--panel-raised);
    font-size: 11px;
    font-weight: 700;
    line-height: 1.6;
    text-transform: uppercase;
  }
  .tag.stop,
  .tag.penalty {
    border-color: var(--flag-red);
    background: var(--flag-red);
  }
  .tag.flag,
  .tag.safetyCar {
    border-color: var(--flag-yellow);
    background: var(--flag-yellow);
    color: var(--ink);
  }
  .tag.overtake {
    border-color: var(--flag-blue);
    background: var(--flag-blue);
  }
  .tag.pit {
    border-color: var(--text-soft);
    background: var(--text-soft);
    color: var(--ink);
  }
  .tag.served {
    border-color: var(--flag-green);
    background: var(--flag-green);
    color: var(--ink);
  }
</style>
