<script lang="ts">
  // Under the driver's name while a Safety Car or VSC is out: what a stop costs now and
  // where he would come out: his new place, and the cars just ahead and behind.
  // A wide window also has the "gap ladder": the bar is the gap in seconds, the yellow
  // zone is what a stop costs, and every car inside it would get past him.
  import { driverName } from "./driverName";
  import { i18n } from "./i18n/i18n.svelte";
  import { seconds } from "./race";
  import { readableColour } from "./rcm";
  import type { Ladder } from "./safetyCar";

  let { ladder, phase, loss }: { ladder: Ladder; phase: "safetyCar" | "virtualSafetyCar"; loss: number } = $props();

  const stop = $derived(ladder.stop);
  const colour = (c: string) => (c ? readableColour(c) : "var(--text)");
  const name = (c: { tla: string; number: string }) => c.tla || `#${c.number}`;
  const pct = (n: number) => `${(Math.min(1, Math.max(0, n)) * 100).toFixed(2)}%`;

  let width = $state(0);
  /**
   * Names only for him and the two cars he would come out between. Each goes above or
   * below the bar, wherever there is room; without room the dot stays unnamed.
   */
  const placed = $derived.by(() => {
    const named = new Set([stop.ahead?.number, stop.behind?.number, stop.number]);
    // Room one label needs, as a share of the bar (a name is about three letters wide).
    const room = width > 0 ? 42 / width : 0.12;
    const taken: Record<"above" | "below", number[]> = { above: [], below: [] };
    const rows = new Map<string, "above" | "below" | null>();
    const order = [...ladder.cars].sort((a, b) => Number(b.me) - Number(a.me) || a.at - b.at);
    for (const c of order) {
      if (!named.has(c.number)) continue;
      // His own name goes below; the others above when there is room.
      const tries: ("above" | "below")[] = c.me ? ["below", "above"] : ["above", "below"];
      const row = tries.find((r) => taken[r].every((x) => Math.abs(c.at - x) >= room)) ?? null;
      if (row) taken[row].push(c.at);
      rows.set(c.number, row);
    }
    return ladder.cars.map((c) => ({ ...c, row: rows.get(c.number) ?? null }));
  });

  const verdict = $derived(
    stop.verdict === "costs"
      ? i18n.t(stop.passedBy.length === 1 ? "sc.costsOne" : "sc.costsMany", { n: stop.passedBy.length })
      : i18n.t(stop.verdict === "tight" ? "sc.tight" : "sc.free"),
  );
</script>

<section class="ladder">
  <div class="head">
    <span class="what long">{i18n.t(`sc.bar.${phase}`, { s: seconds(loss) })}</span>
    <span class="what short">{i18n.t(`sc.barShort.${phase}`, { s: seconds(loss) })}</span>
    <span class="verdict {stop.verdict}">{verdict}</span>
  </div>
  <div class="track" aria-hidden="true" bind:clientWidth={width}>
    <div class="axis"></div>
    <div class="zone" style="left: {pct(ladder.zone.from)}; width: {pct(ladder.zone.to - ladder.zone.from)}"></div>
    <div class="ghost" style="left: {pct(ladder.zone.to)}"></div>
    {#each placed as c (c.number)}
      <div class={["dot", { me: c.me }]} style="left: {pct(c.at)}; background: {colour(c.colour)}"></div>
      {#if c.row}<div class={["label", { below: c.row === "below", me: c.me }]} style="left: {pct(c.at)}; color: {c.me ? 'var(--text)' : colour(c.colour)}">{name(c)}</div>{/if}
    {/each}
  </div>
  <div class="after">
    <div>
      <small>{i18n.t("sc.afterStop")}</small>
      <b class="rejoin">P{stop.rejoin ?? "–"}</b>
    </div>
    {#each [{ side: "ahead", car: stop.ahead }, { side: "behind", car: stop.behind }] as const as n (n.side)}
      <div>
        <small>{i18n.t(`driver.${n.side}`)}</small>
        {#if n.car}
          <span class="car"><b {...driverName(n.car.number, n.car.colour)}>{name(n.car)}</b> <span class="gap">{seconds(n.car.margin)} s</span></span>
        {:else}
          <span class="none">{i18n.t("sc.nobody")}</span>
        {/if}
      </div>
    {/each}
  </div>
</section>

<style>
  .ladder {
    container-type: inline-size;
    padding: 0.5em 0.8em 0.6em;
    border-bottom: 1px solid var(--hairline);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5em;
    font-size: var(--size-label);
  }
  .what {
    color: var(--alert-yellow);
    font-weight: 700;
  }
  .what.short {
    display: none;
  }
  .verdict {
    flex: none;
    padding: 0.1em 0.5em;
    border-radius: var(--corner);
    font-weight: 700;
  }
  .verdict.free {
    background: var(--good-bg);
    color: var(--good-soft);
  }
  .verdict.tight {
    background: var(--doubt-bg);
    color: var(--doubt-soft);
  }
  .verdict.costs {
    background: var(--bad-bg);
    color: var(--bad-soft);
  }
  .track {
    position: relative;
    height: 3.6em;
    margin: 0.2em 0.9em;
    font-size: var(--size-label);
  }
  .axis {
    position: absolute;
    left: -0.9em;
    right: -0.9em;
    top: 1.75em;
    height: 2px;
    background: var(--hairline);
  }
  .zone {
    position: absolute;
    top: 1.15em;
    height: 1.3em;
    border: 1px dashed var(--alert-yellow);
    background: repeating-linear-gradient(45deg, color-mix(in srgb, var(--alert-yellow) 18%, transparent) 0 5px, color-mix(in srgb, var(--alert-yellow) 7%, transparent) 5px 10px);
  }
  .ghost {
    position: absolute;
    top: 1.2em;
    width: 1.1em;
    height: 1.1em;
    border: 2px dashed var(--text);
    border-radius: 50%;
    transform: translateX(-50%);
  }
  .dot {
    position: absolute;
    top: 1.25em;
    width: 1em;
    height: 1em;
    border: 2px solid var(--panel);
    border-radius: 50%;
    transform: translateX(-50%);
  }
  .dot.me {
    top: 1.1em;
    width: 1.3em;
    height: 1.3em;
    border-color: var(--text);
    z-index: 1;
  }
  .label {
    position: absolute;
    top: 0;
    transform: translateX(-50%);
    font-weight: 700;
    font-size: var(--size-small);
    white-space: nowrap;
  }
  .label.below {
    top: 2.6em;
  }
  .after {
    display: grid;
    grid-template-columns: auto 1fr 1fr;
    gap: 0 1.1em;
    margin-top: 0.4em;
    font-variant-numeric: tabular-nums;
  }
  .after > div {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .after > div + div {
    padding-left: 0.8em;
    border-left: 1px solid var(--hairline);
  }
  .after small {
    color: var(--text-muted);
    font-size: var(--size-label);
    white-space: nowrap;
  }
  .after .rejoin {
    color: var(--alert-yellow);
    font-size: 1.3em;
    line-height: 1.2;
  }
  .car,
  .none {
    margin-block: auto;
    white-space: nowrap;
  }
  .gap {
    color: var(--text-soft);
    font-size: var(--size-small);
  }
  .none {
    color: var(--text-muted);
  }
  /* Too narrow for a bar that can be read: only the outcome. */
  @container (max-width: 36em) {
    .track,
    .what.long {
      display: none;
    }
    .what.short {
      display: inline;
    }
  }
  @container (max-width: 21em) {
    .after {
      gap: 0 0.45em;
    }
    .after > div + div {
      padding-left: 0.4em;
    }
  }
</style>
