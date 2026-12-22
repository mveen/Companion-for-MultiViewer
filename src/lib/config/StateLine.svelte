<script lang="ts">
  import { tileTone, type TileState } from "../configView";
  import { i18n } from "../i18n/i18n.svelte";

  let { state, text = "" }: { state: TileState; text?: string } = $props();
</script>

<span class="state {tileTone(state)}"><span class="dot"></span><span class="label">{text || i18n.t(`config.state.${state}`)}</span></span>

<style>
  .state {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
    color: var(--c-soft);
  }
  .state.off {
    color: var(--c-muted);
  }
  .state.warn {
    color: var(--c-warn-text);
  }
</style>
