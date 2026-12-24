<script lang="ts">
  type Props = { on: boolean; onclick: () => void; label?: string; labelledby?: string; title?: string; disabled?: boolean };
  let { on, onclick, label = "", labelledby = "", title = "", disabled = false }: Props = $props();
</script>

<button
  class={["switch", { on }]}
  role="switch"
  aria-checked={on}
  aria-label={labelledby ? undefined : label}
  aria-labelledby={labelledby || undefined}
  title={title || undefined}
  {disabled}
  {onclick}
>
  <span class="knob"></span>
</button>

<style>
  .switch {
    flex: none;
    position: relative;
    width: 46px;
    height: 26px;
    padding: 0;
    background: transparent;
    border: 2px solid var(--c-off);
    border-radius: 13px;
  }
  .switch .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--c-off);
  }
  .switch.on {
    background: var(--c-accent);
    border-color: var(--c-accent);
  }
  .switch.on .knob {
    left: 22px;
    background: var(--c-on-accent);
  }
  .switch:disabled {
    opacity: 0.4;
  }
</style>
