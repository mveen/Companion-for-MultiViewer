<script lang="ts">
  import { live } from "../live.svelte";

  /** `none`: what the first line, without a driver, says. */
  let { value, labelledby, onchange, none }: { value: string; labelledby: string; onchange: (number: string) => void; none: string } = $props();
  const cars = $derived([...(live.field?.cars ?? [])].sort((a, b) => Number(a.number) - Number(b.number)));
</script>

<div class="select">
  <select aria-labelledby={labelledby} {value} onchange={(e) => onchange(e.currentTarget.value)}>
    <option value="">{none}</option>
    {#if value && !cars.some((c) => c.number === value)}
      <option {value}>#{value}</option>
    {/if}
    {#each cars as c (c.number)}
      <option value={c.number}>#{c.number} {c.name || c.tla}</option>
    {/each}
  </select>
</div>
