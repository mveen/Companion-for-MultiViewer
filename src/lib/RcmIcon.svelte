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
    /* Same soft shadow as the text. */
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.7)) drop-shadow(0 0 3px rgba(0, 0, 0, 0.35));
  }
</style>
