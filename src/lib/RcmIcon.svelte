<script lang="ts">
  import { ICON_FOR, ICON_SVG, TONE_COLOUR, type MessageKind } from "./rcmIcons";

  let { kind }: { kind: MessageKind } = $props();
  const entry = $derived(ICON_FOR[kind] ?? ICON_FOR.other);
</script>

<svg
  class="icon"
  viewBox="0 0 24 24"
  style="color: {TONE_COLOUR[entry.tone]}"
  aria-hidden="true"
>
  {@html ICON_SVG[entry.icon]}
</svg>

<style>
  .icon {
    flex: none;
    width: 2.3em;
    height: 2.3em;
    /* Dark outline so the icon is visible on any picture. */
    filter: drop-shadow(0 0 1px #000) drop-shadow(0 0 1px #000) drop-shadow(0 0 2px rgba(0, 0, 0, 0.8));
  }
</style>
