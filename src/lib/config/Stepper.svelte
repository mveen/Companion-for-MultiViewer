<script lang="ts">
  import { i18n } from "../i18n/i18n.svelte";

  /** `id`: the element that names this number. */
  type Props = { id: string; value: number; min: number; max: number; set: (n: number) => void; step?: number; unit?: string };
  let { id, value, min, max, set, step = 1, unit = "" }: Props = $props();
</script>

<div class="stepper" role="group" aria-labelledby={id}>
  <button type="button" aria-label={i18n.t("config.decrease")} disabled={value <= min} onclick={() => set(value - step)}>−</button>
  <input type="number" {min} {max} {step} {value} aria-labelledby={id} onchange={(e) => set(e.currentTarget.valueAsNumber)} />
  {#if unit}<span class="unit" aria-hidden="true">{unit}</span>{/if}
  <button type="button" aria-label={i18n.t("config.increase")} disabled={value >= max} onclick={() => set(value + step)}>+</button>
</div>

<style>
  .stepper {
    flex: none;
    display: flex;
    align-items: center;
    height: 36px;
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    background: var(--c-card);
    overflow: hidden;
  }
  .stepper button {
    width: 34px;
    height: 34px;
    border: 0;
    background: transparent;
    font-size: 16px;
  }
  .stepper button:disabled {
    color: var(--c-off-text);
  }
  .stepper input {
    width: 44px;
    height: 34px;
    box-sizing: border-box;
    padding: 0;
    border: 0;
    border-left: 1px solid var(--c-line);
    border-right: 1px solid var(--c-line);
    background: transparent;
    color: var(--c-text);
    font: inherit;
    text-align: center;
    appearance: textfield;
    -moz-appearance: textfield;
  }
  .stepper .unit + button,
  .stepper input:has(+ .unit) {
    border-right: 0;
  }
  .stepper .unit {
    padding-right: 8px;
    margin-left: -6px;
    color: var(--c-muted);
    border-right: 1px solid var(--c-line);
    height: 34px;
    line-height: 34px;
  }
  .stepper input::-webkit-outer-spin-button,
  .stepper input::-webkit-inner-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }
</style>
