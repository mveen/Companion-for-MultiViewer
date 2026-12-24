<script lang="ts">
  import { TYRE_COLOURS } from "./windowData";
  let { compound }: { compound: string } = $props();
</script>

<i style="border-color: {TYRE_COLOURS[compound] ?? 'var(--text-muted)'}" title={compound}>{compound.slice(0, 1) || "?"}</i>

<style>
  i {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.7em;
    height: 1.7em;
    box-sizing: border-box;
    border: 0.2em solid;
    border-radius: 50%;
    font-style: normal;
    font-weight: 700;
    font-size: var(--size-small);
  }
</style>
