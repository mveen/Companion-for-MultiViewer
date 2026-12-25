<script lang="ts">
  /** `d`: the drawing (configIcons.ts). `size`: in px, or a text such as "1.4em" to grow with the text. */
  let { d, size }: { d: string; size: number | string } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path {d} /></svg>
