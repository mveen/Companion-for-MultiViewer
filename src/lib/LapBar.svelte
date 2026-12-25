<script lang="ts">
  // The mini sectors of a lap in progress, in the colours of F1 timing. Only a picture: the
  // sector times and the expected position say the same in words.
  import type { FlyingSector } from "./flying";

  let { sectors }: { sectors: readonly FlyingSector[] } = $props();
</script>

<div class="lap" aria-hidden="true">
  {#each sectors as sector, i (i)}
    <span class="sector" style:flex-grow={sector.blocks.length}>
      {#each sector.blocks as block, j (j)}<i class={block}></i>{/each}
    </span>
  {/each}
</div>

<style>
  .lap {
    display: flex;
    gap: 0.45em;
  }
  .sector {
    display: flex;
    flex: 1 1 0;
    gap: 2px;
  }
  i {
    flex: 1;
    height: var(--bar-height, 0.4em);
    border-radius: 1px;
    background: var(--hairline);
  }
  .best {
    background: var(--fastest);
  }
  .own {
    background: var(--good);
  }
  .slower {
    background: var(--alert-yellow);
  }
  .unknown {
    background: var(--text-muted);
  }
  .here {
    background: var(--text);
  }
</style>
