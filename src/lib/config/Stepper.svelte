<script lang="ts">
  // Not <input type="number">: macOS writes its decimals the way the language does, while
  // every other number in the app has a decimal point. Typing a comma works too.
  import { i18n } from "../i18n/i18n.svelte";
  import { parseNumber } from "../numberText";

  /** `id`: the element that names this number, or several with a space between them. */
  type Props = { id: string; value: number; min: number; max: number; set: (n: number) => void; step?: number; unit?: string };
  let { id, value, min, max, set, step = 1, unit = "" }: Props = $props();

  function typed(input: HTMLInputElement) {
    const n = parseNumber(input.value);
    if (n !== "" && Number.isFinite(n)) set(n);
    // The value may have been refused or kept within its limits: show what it is now.
    input.value = String(value);
  }

  function arrows(e: KeyboardEvent) {
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    e.preventDefault();
    const next = value + (e.key === "ArrowUp" ? step : -step);
    set(Math.min(max, Math.max(min, next)));
  }
</script>

<div class="stepper" role="group" aria-labelledby={id}>
  <button type="button" aria-label={i18n.t("config.decrease")} disabled={value <= min} onclick={() => set(value - step)}>−</button>
  <input
    type="text"
    inputmode="decimal"
    autocomplete="off"
    role="spinbutton"
    aria-labelledby={id}
    aria-valuenow={value}
    aria-valuemin={min}
    aria-valuemax={max}
    aria-valuetext={unit ? `${value} ${unit}` : undefined}
    {value}
    onchange={(e) => typed(e.currentTarget)}
    onkeydown={arrows}
  />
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
  }
  .stepper input:focus-visible {
    outline: 2px solid var(--c-focus);
    outline-offset: -2px;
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
</style>
