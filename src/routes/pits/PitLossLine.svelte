<script lang="ts">
  // The pit loss Companion uses, where it comes from, and a way to type in the two
  // values the broadcast shows before the race (normal and under the VSC). Typed
  // values are kept per circuit and go above everything Companion measures or knows.
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { seconds } from "../../lib/race";
  import type { StopCost } from "../../lib/safetyCar";
  import { OWN_LOSS_MAX, OWN_LOSS_MIN } from "../../lib/settings";
  import { settings } from "../../lib/settings.svelte";
  import { parseNumber } from "../../lib/numberText";

  let { cost, circuit, measuredStops }: { cost: StopCost; circuit: number | null; measuredStops: number } = $props();

  const own = $derived(circuit === null ? undefined : settings.value.pitLossOwn[String(circuit)]);
  let editing = $state(false);
  let normalText = $state("");
  let vscText = $state("");
  let error = $state(false);

  const text = $derived.by(() => {
    const l = cost.normal;
    const s = seconds(l.seconds);
    switch (l.source) {
      case "own":
        return i18n.t("pits.lossOwn", { s });
      case "measured":
        return i18n.t("pits.lossMeasured", { s, n: measuredStops });
      case "circuit":
        return l.circuit ? i18n.t("pits.lossCircuit", { s, n: l.circuit.stops, from: l.circuit.from, to: l.circuit.to }) : "";
      default:
        return i18n.t("pits.lossSetting", { s });
    }
  });

  function open() {
    normalText = own?.normal != null ? String(own.normal) : "";
    vscText = own?.vsc != null ? String(own.vsc) : "";
    error = false;
    editing = true;
  }

  /** "" = not set; otherwise a number in range, with a comma or a point. */
  function read(value: string): number | null | undefined {
    const n = parseNumber(value);
    if (n === "") return null;
    return Number.isFinite(n) && n >= OWN_LOSS_MIN && n <= OWN_LOSS_MAX ? Math.round(n * 10) / 10 : undefined;
  }

  function save() {
    if (circuit === null) return;
    const normal = read(normalText);
    const vsc = read(vscText);
    if (normal === undefined || vsc === undefined) {
      error = true;
      return;
    }
    const all = { ...settings.value.pitLossOwn };
    if (normal === null && vsc === null) delete all[String(circuit)];
    else all[String(circuit)] = { normal, vsc };
    settings.update({ pitLossOwn: all });
    editing = false;
  }

  function clear() {
    if (circuit === null) return;
    const all = { ...settings.value.pitLossOwn };
    delete all[String(circuit)];
    settings.update({ pitLossOwn: all });
    editing = false;
  }
</script>

<div class="loss" data-no-unlock>
  {#if editing}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        save();
      }}
    >
      <span class="muted">{i18n.t("pits.own.title")}</span>
      <label>{i18n.t("pits.own.normal")} <input inputmode="decimal" bind:value={normalText} size="4" /> s</label>
      <label>{i18n.t("pits.own.vsc")} <input inputmode="decimal" bind:value={vscText} size="4" /> s</label>
      <button type="submit">{i18n.t("pits.own.save")}</button>
      {#if own}<button type="button" onclick={clear}>{i18n.t("pits.own.clear")}</button>{/if}
      <button type="button" onclick={() => (editing = false)}>{i18n.t("pits.own.cancel")}</button>
      {#if error}<small class="error">{i18n.t("pits.own.invalid", { min: OWN_LOSS_MIN, max: OWN_LOSS_MAX })}</small>{/if}
    </form>
  {:else}
    <small class="muted">{text}</small>
    {#if circuit !== null}
      <button class="edit" onclick={open}>{i18n.t(own ? "pits.own.change" : "pits.own.enter")}</button>
    {/if}
  {/if}
</div>

<style>
  .loss {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3em 0.6em;
    cursor: default;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3em 0.6em;
    font-size: var(--size-small);
  }
  input {
    width: 3.5em;
    padding: 0.1em 0.3em;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: var(--panel-raised);
    color: var(--text);
    font: inherit;
    text-align: right;
  }
  button {
    padding: 0.1em 0.5em;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: transparent;
    color: inherit;
    font: inherit;
    font-size: var(--size-small);
    cursor: pointer;
  }
  form button[type="submit"] {
    border-color: var(--control-on);
    background: var(--message-blue);
  }
  .edit {
    font-size: var(--size-label);
  }
  .muted {
    color: var(--text-muted);
  }
  .error {
    flex-basis: 100%;
    color: var(--bad);
  }
</style>
