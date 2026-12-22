<script lang="ts">
  /** `d`: the drawing (configIcons.ts). */
  let { d, size }: { d: string; size: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path {d} /></svg>
