<script lang="ts">
  // The "gap ladder" under the driver's name while a Safety Car or VSC is out:
  // the bar is the gap in seconds, the yellow zone is what a stop costs now, and
  // every car inside it would get past him if he pitted now.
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
   * Names only for the cars that matter: him, the cars that would get past, and
   * the car he comes out ahead of. Each goes above or below the bar, wherever
   * there is room; without room the dot stays unnamed rather than overlap.
   */
  const placed = $derived.by(() => {
    const named = new Set([...stop.passedBy.map((c) => c.number), stop.behind?.number, stop.number]);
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
    <span class="what">{i18n.t(`sc.bar.${phase}`, { s: seconds(loss) })}</span>
    <span class="verdict {stop.verdict}">{verdict}</span>
  </div>
  <div class="track" aria-hidden="true" bind:clientWidth={width}>
    <div class="axis"></div>
    <div class="zone" style="left: {pct(ladder.zone.from)}; width: {pct(ladder.zone.to - ladder.zone.from)}"></div>
    <div class="ghost" style="left: {pct(ladder.zone.to)}"></div>
    {#each placed as c (c.number)}
      <div class="dot" class:me={c.me} style="left: {pct(c.at)}; background: {colour(c.colour)}"></div>
      {#if c.row}<div class="label" class:below={c.row === "below"} class:me={c.me} style="left: {pct(c.at)}; color: {c.me ? 'var(--text)' : colour(c.colour)}">{name(c)}</div>{/if}
    {/each}
  </div>
  <p class="line">
    {#if stop.rejoin !== null}<b class="rejoin">{i18n.t("sc.rejoinsAt", { p: stop.rejoin })}</b>{/if}
    {#if stop.passedBy.length}
      {i18n.t("sc.wouldPass", { tlas: stop.passedBy.map(name).join(", ") })}
    {/if}
    {#if stop.behind}
      {i18n.t("sc.comesOut", { s: seconds(stop.behind.margin), tla: name(stop.behind) })}
    {:else}
      {i18n.t("sc.nobodyBehind")}
    {/if}
  </p>
</section>

<style>
  .ladder {
    padding: 0.5em 0.8em 0.6em;
    border-bottom: 1px solid var(--hairline);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5em;
    font-size: 0.8em;
  }
  .what {
    color: var(--alert-yellow);
    font-weight: 700;
  }
  .verdict {
    flex: none;
    padding: 0.1em 0.5em;
    border-radius: var(--corner);
    font-weight: 700;
  }
  .verdict.free {
    background: #1f5e37;
    color: #b8f5c9;
  }
  .verdict.tight {
    background: #5e4c13;
    color: #ffe9a0;
  }
  .verdict.costs {
    background: #6b2a1c;
    color: #ffc9b8;
  }
  .track {
    position: relative;
    height: 3.6em;
    margin: 0.2em 0.9em;
    font-size: 0.8em;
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
    background: repeating-linear-gradient(45deg, rgba(240, 214, 42, 0.18) 0 5px, rgba(240, 214, 42, 0.07) 5px 10px);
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
    font-size: 0.85em;
    white-space: nowrap;
  }
  .label.below {
    top: 2.6em;
  }
  .line {
    margin: 0.2em 0 0;
    font-size: 0.8em;
    color: var(--text-soft);
  }
  .rejoin {
    margin-right: 0.3em;
    color: var(--alert-yellow);
  }
</style>
