<script lang="ts">
  // The time of a lap in progress. The core sends it twice a second, here it runs on smoothly.
  import { onMount } from "svelte";
  import { live } from "./live.svelte";
  import { lapNow, runningTime } from "./quali";

  let { lapMs, paused }: { lapMs: number; paused: boolean } = $props();

  let receivedAt = $state(performance.now());
  let tick = $state(performance.now());
  $effect(() => {
    void live.quali;
    receivedAt = performance.now();
  });
  onMount(() => {
    const timer = setInterval(() => (tick = performance.now()), 100);
    return () => clearInterval(timer);
  });

  // The time sits still on its decimal point: the font has no tabular figures, so each
  // part is a box as wide as the widest digits it can hold.
  const WHOLE_GHOSTS = Array.from({ length: 10 }, (_, d) => `${d}:${d}${d}`);
  const TENTH_GHOSTS = Array.from({ length: 10 }, (_, d) => String(d));

  /** "1:02.3" → ["1:02", "3"]. */
  const parts = $derived(runningTime((lapNow(lapMs, receivedAt, tick, paused) ?? 0) / 1000).split("."));
</script>

<span class="clock whole"
  >{#each WHOLE_GHOSTS as ghost (ghost)}<span class="ghost" aria-hidden="true">{ghost}</span>{/each}<span>{parts[0]}</span></span
>.<span class="clock tenth"
  >{#each TENTH_GHOSTS as ghost (ghost)}<span class="ghost" aria-hidden="true">{ghost}</span>{/each}<span>{parts[1]}</span></span
>

<style>
  .clock {
    display: inline-grid;
  }
  .whole {
    justify-items: end;
  }
  .tenth {
    justify-items: start;
  }
  .clock > span {
    grid-area: 1 / 1;
  }
  .ghost {
    visibility: hidden;
  }
</style>
