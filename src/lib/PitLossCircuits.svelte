<script lang="ts">
  // The "Pit loss per circuit" view in the configuration window: for every circuit
  // what a stop costs normally and under the VSC, where each value comes from, and
  // a box to type in your own value (kept in settings.pitLossOwn, as in the
  // Pit stops window). The numbers come from pitLossTable.ts.
  import { onMount } from "svelte";
  import { i18n } from "./i18n/i18n.svelte";
  import type { MessageKey } from "./i18n/core";
  import { settings } from "./settings.svelte";
  import { OWN_LOSS_MAX, OWN_LOSS_MIN } from "./settings";
  import { FEW_STOPS, pitLossRows, unknownCircuit, withOwn, withoutOwn, type NormalSource, type PitLossRow, type VscSource } from "./pitLossTable";
  import { parseNumber } from "./numberText";

  let { onback }: { onback: () => void } = $props();

  type Filter = "all" | "own" | "check";
  let filter = $state<Filter>("all");
  let error = $state("");
  let scroller = $state<HTMLElement>();

  const rows = $derived(pitLossRows(settings.value));
  const other = $derived(unknownCircuit(settings.value));
  const needsCheck = (r: PitLossRow) => r.normalSource === "few" || r.normalSource === "default";
  const counts = $derived({ all: rows.length, own: rows.filter((r) => r.own).length, check: rows.filter(needsCheck).length });
  const shown = $derived(rows.filter((r) => (filter === "all" ? true : filter === "own" ? r.own : needsCheck(r))));

  const one = (n: number) => n.toFixed(1);
  const years = (from: number, to: number) => (from === to ? String(from) : `${from}–${String(to).slice(2)}`);
  const badgeKey = (src: NormalSource | VscSource) => `pitTable.src.${src === "share" ? "default" : src}` as MessageKey;

  function normalNote(r: PitLossRow): string {
    if (r.normalSource === "own") return r.history ? i18n.t("pitTable.note.data", { s: one(r.history.seconds) }) : i18n.t("pitTable.note.noData");
    if (r.history) return i18n.t("pitTable.note.history", { n: r.history.stops, years: years(r.history.from, r.history.to) });
    return i18n.t("pitTable.note.noData");
  }
  function vscNote(r: PitLossRow): string {
    if (r.vscSource === "data") return i18n.t("pitTable.note.vscData", { n: r.vscStops });
    if (r.vscSource === "share") return i18n.t("pitTable.note.share", { p: settings.value.vscLossShare });
    return "";
  }

  /** "" = back to the data; otherwise seconds in range, with a comma or a point. */
  function read(text: string): number | null | undefined {
    const n = parseNumber(text);
    if (n === "") return null;
    return Number.isFinite(n) && n >= OWN_LOSS_MIN && n <= OWN_LOSS_MAX ? Math.round(n * 10) / 10 : undefined;
  }

  function change(r: PitLossRow, part: "normal" | "vsc", input: HTMLInputElement) {
    const value = read(input.value);
    if (value === undefined) {
      error = i18n.t("pitTable.invalid", { name: r.name, min: OWN_LOSS_MIN, max: OWN_LOSS_MAX });
      input.value = one(part === "normal" ? r.normal : r.vsc);
      return;
    }
    error = "";
    settings.update({ pitLossOwn: withOwn(settings.value.pitLossOwn, r.key, part, value) });
    // The row may show the same number as before (the data value typed in): keep the box in step.
    input.value = one(part === "normal" ? (value ?? r.normal) : (value ?? r.vsc));
  }

  function reset(r: PitLossRow) {
    error = "";
    settings.update({ pitLossOwn: withoutOwn(settings.value.pitLossOwn, r.key) });
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && !(e.target instanceof HTMLInputElement)) onback();
  }

  onMount(() => scroller?.focus({ preventScroll: true }));
</script>

<svelte:window {onkeydown} />

{#snippet badge(src: NormalSource | VscSource)}
  <span class="badge {src === 'share' ? 'default' : src}">{i18n.t(badgeKey(src))}</span>
{/snippet}

<div class="pitloss" bind:this={scroller} tabindex="-1">
  <div class="bar">
    <button class="back" onclick={onback}>
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
      {i18n.t("about.back")}
    </button>
  </div>

  <section class="card" aria-labelledby="pitloss-title">
    <h2 id="pitloss-title">{i18n.t("pitTable.title")}</h2>
    <p>{i18n.t("pitTable.intro")}</p>
    <ul class="legend">
      <li>{@render badge("data")} {i18n.t("pitTable.legend.data")}</li>
      <li>{@render badge("few")} {i18n.t("pitTable.legend.few", { n: FEW_STOPS })}</li>
      <li>{@render badge("default")} {i18n.t("pitTable.legend.default")}</li>
      <li>{@render badge("own")} {i18n.t("pitTable.legend.own")}</li>
    </ul>
    <div class="segmented" role="group" aria-label={i18n.t("pitTable.title")}>
      <button aria-pressed={filter === "all"} onclick={() => (filter = "all")}>{i18n.t("pitTable.filter.all", { n: counts.all })}</button>
      <button aria-pressed={filter === "own"} onclick={() => (filter = "own")}>{i18n.t("pitTable.filter.own", { n: counts.own })}</button>
      <button aria-pressed={filter === "check"} onclick={() => (filter = "check")}>{i18n.t("pitTable.filter.check", { n: counts.check })}</button>
    </div>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </section>

  <section class="card table">
    <table>
      <thead>
        <tr>
          <th scope="col">{i18n.t("pitTable.col.circuit")}</th>
          <th scope="col" class="num">{i18n.t("pitTable.col.normal")}</th>
          <th scope="col">{i18n.t("pitTable.col.basis")}</th>
          <th scope="col" class="num">{i18n.t("pitTable.col.vsc")}</th>
          <th scope="col">{i18n.t("pitTable.col.basis")}</th>
          <th scope="col"><span class="sr">{i18n.t("pitTable.reset")}</span></th>
        </tr>
      </thead>
      <tbody>
        {#each shown as r (r.key)}
          <tr class:mine={r.own}>
            <th scope="row">{r.name}</th>
            <td class="num">
              <input
                class:own={r.normalSource === "own"}
                inputmode="decimal"
                value={one(r.normal)}
                aria-label={i18n.t("pitTable.inputNormal", { name: r.name })}
                onchange={(e) => change(r, "normal", e.currentTarget)}
              /> s
            </td>
            <td>{@render badge(r.normalSource)} <small>{normalNote(r)}</small></td>
            <td class="num">
              <input
                class:own={r.vscSource === "own"}
                inputmode="decimal"
                value={one(r.vsc)}
                aria-label={i18n.t("pitTable.inputVsc", { name: r.name })}
                onchange={(e) => change(r, "vsc", e.currentTarget)}
              /> s
            </td>
            <td>{@render badge(r.vscSource)} <small>{vscNote(r)}</small></td>
            <td class="end">
              {#if r.own}
                <button class="reset" title={i18n.t("pitTable.resetTitle", { name: r.name })} onclick={() => reset(r)}>↺ {i18n.t("pitTable.reset")}</button>
              {/if}
            </td>
          </tr>
        {:else}
          <tr><td colspan="6" class="none">{i18n.t(filter === "own" ? "pitTable.none" : "pitTable.noneCheck")}</td></tr>
        {/each}
        {#if filter === "all"}
          <tr class="other">
            <th scope="row">{i18n.t("pitTable.other")}</th>
            <td class="num">{one(other.normal)} s</td>
            <td>{@render badge("default")} <small>{i18n.t("pitTable.otherNote")}</small></td>
            <td class="num">{one(other.vsc)} s</td>
            <td>{@render badge("share")} <small>{i18n.t("pitTable.note.share", { p: settings.value.vscLossShare })}</small></td>
            <td></td>
          </tr>
        {/if}
      </tbody>
    </table>
  </section>
</div>

<style>
  .pitloss {
    display: flex;
    flex-direction: column;
    gap: 12px;
    outline: none;
  }
  .bar {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    padding: 8px 0;
    background: var(--c-bg);
    border-bottom: 1px solid var(--c-line);
  }
  button {
    font: inherit;
    cursor: pointer;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 0 12px;
    background: var(--c-accent);
    color: var(--c-on-accent);
    border: 1px solid var(--c-accent-line);
    border-radius: 2px;
    font-weight: 600;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px 18px;
    background: var(--c-card);
    border: 1px solid var(--c-line);
    border-radius: 2px;
  }
  h2,
  p {
    margin: 0;
  }
  h2 {
    font-size: 14px;
  }
  p {
    max-width: 90ch;
    color: var(--c-soft);
  }
  .error {
    color: var(--c-error);
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 16px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12px;
    color: var(--c-muted);
  }
  .segmented {
    display: inline-flex;
    flex-wrap: wrap;
    align-self: flex-start;
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    overflow: hidden;
  }
  .segmented button {
    padding: 6px 14px;
    border: 0;
    background: transparent;
    color: var(--c-text);
  }
  .segmented button[aria-pressed="true"] {
    background: var(--c-accent);
    color: var(--c-on-accent);
  }
  .badge {
    display: inline-block;
    padding: 1px 7px;
    border: 1px solid var(--c-line);
    border-radius: 999px;
    font-size: 11.5px;
    white-space: nowrap;
  }
  .badge.data {
    background: var(--c-ok-bg);
    border-color: var(--c-ok-line);
    color: var(--c-ok-text);
  }
  .badge.few,
  .badge.default {
    background: var(--c-warn-bg);
    border-color: var(--c-warn-line);
    color: var(--c-warn-text);
  }
  .badge.own {
    background: var(--c-chip-bg);
    border-color: var(--c-chip-line);
    color: var(--c-chip-text);
  }
  .table {
    padding: 4px 18px;
    overflow-x: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  thead th {
    padding: 8px 6px;
    border-bottom: 1px solid var(--c-line);
    font-size: 12px;
    font-weight: 500;
    text-align: left;
    color: var(--c-muted);
  }
  tbody th {
    font-weight: 600;
    text-align: left;
    color: var(--c-text);
  }
  tbody th,
  td {
    padding: 5px 6px;
    border-bottom: 1px solid var(--c-line);
    color: var(--c-soft);
    white-space: nowrap;
  }
  thead th.num,
  td.num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  td small {
    font-size: 12px;
    color: var(--c-muted);
  }
  td.end {
    text-align: right;
  }
  tr.mine > * {
    background: var(--c-sel);
  }
  tr.other > * {
    border-bottom: 0;
    color: var(--c-muted);
  }
  tr.other th {
    font-weight: 500;
    color: var(--c-muted);
  }
  .none {
    padding: 14px 6px;
    color: var(--c-muted);
    white-space: normal;
  }
  input {
    width: 52px;
    padding: 3px 5px;
    border: 1px solid var(--c-btn-line);
    border-radius: 4px;
    background: var(--c-field);
    color: var(--c-text);
    font: inherit;
    text-align: right;
  }
  input.own {
    border-color: var(--c-chip-line);
    background: var(--c-chip-bg);
    color: var(--c-chip-text);
    font-weight: 600;
  }
  .reset {
    padding: 2px 4px;
    border: 0;
    background: transparent;
    color: var(--c-accent-line);
    cursor: pointer;
  }
  :global(:root[data-theme="light"]) .reset {
    color: var(--c-accent);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  /* Narrow window: the notes behind the labels go, the numbers and labels stay. */
  @media (max-width: 820px) {
    td small {
      display: none;
    }
  }
</style>
