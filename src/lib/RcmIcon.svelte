<script lang="ts">
  import type { MessageKind } from "./coreTypes";
  import { ICON_FOR, ICON_SVG, TONE_COLOUR } from "./rcmIcons";

  /** `colour` replaces the tone colour and `knockout` the colour of text cut out of a shape, for an icon on a coloured tile. */
  let { kind, colour, knockout }: { kind: MessageKind; colour?: string; knockout?: string } = $props();
  const entry = $derived(ICON_FOR[kind] ?? ICON_FOR.other);
</script>

<svg
  class="icon"
  viewBox="0 0 24 24"
  style="color: {colour ?? TONE_COLOUR[entry.tone]}{knockout ? `; --knockout: ${knockout}` : ''}"
  aria-hidden="true"
>
  {@html ICON_SVG[entry.icon]}
</svg>

<style>
  .icon {
    flex: none;
    width: 100%;
    height: 100%;
  }
  /* Letters in a badge (DRS, SC, ...): the tile colour shows through the shape. */
  .icon :global(text) {
    fill: var(--knockout, #111);
  }
</style>
