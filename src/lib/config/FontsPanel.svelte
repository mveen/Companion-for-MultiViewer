<script lang="ts">
  // Which font is used for what in the overlay windows, and choosing your own.
  import type { FontRole } from "../coreTypes";
  import { i18n } from "../i18n/i18n.svelte";
  import { DEFAULT_FONTS, evenDigits, FONT_ROLES } from "../ownFonts";
  import { ownFonts } from "../ownFonts.svelte";
  import { fonts } from "./fonts.svelte";

  // The same in every language, as in F1 timing.
  const SAMPLE_NAMES = "Hamilton · P1 · VER";
  const SAMPLE_TIMES = "1:23.456 · +0.789";
  const SAMPLE_BEST = "1:20.111";

  const own = $derived(FONT_ROLES.some((role) => ownFonts.names[role] !== undefined));

  let ruler = $state<HTMLElement>();
  /** With some fonts a 1 is narrower than a 0. */
  let uneven = $state(false);
  $effect(() => {
    if (!ruler) return;
    // Again for another font.
    uneven = ownFonts.names.digits !== undefined && !evenDigits([...ruler.children].map((digit) => digit.getBoundingClientRect().width));
  });
</script>

{#snippet sample(role: FontRole)}
  {#if role === "names"}<span class="names">{SAMPLE_NAMES}</span>
  {:else if role === "text"}<span class="text">{i18n.t("fonts.sample")} <b>{i18n.t("fonts.sampleBold")}</b></span>
  {:else}<span class="text">{SAMPLE_TIMES} <b>{SAMPLE_BEST}</b></span>{/if}
{/snippet}

<section class="panel page" aria-labelledby="fonts-title">
  <h2 id="fonts-title">{i18n.t("fonts.title")}</h2>
  <p class="intro">{i18n.t("fonts.hint")}</p>
  {#each FONT_ROLES as role (role)}
    {const name = $derived(ownFonts.names[role])}
    <div class="font" id="font-{role}" role="group" aria-labelledby="font-{role}-title">
      <div class="what">
        <h3 id="font-{role}-title">{i18n.t(`fonts.${role}`)}</h3>
        <p class="muted">{i18n.t(`fonts.${role}.use`)}</p>
      </div>
      <div class="sample">{@render sample(role)}</div>
      <div class="choice">
        <span class="current">{#if name === undefined}{i18n.t("fonts.default", { name: DEFAULT_FONTS[role] })}{:else}{name}{/if}</span>
        <button class="ghost" disabled={fonts.busy} aria-describedby="font-{role}-title" onclick={() => fonts.choose(role)}>{i18n.t("fonts.choose")}</button>
        <button class="ghost" disabled={fonts.busy || name === undefined} aria-describedby="font-{role}-title" onclick={() => fonts.reset([role])}>{i18n.t("fonts.reset")}</button>
      </div>
      {#if role === "digits" && uneven}<p class="say warn"><span class="dot"></span>{i18n.t("fonts.uneven")}</p>{/if}
    </div>
  {/each}
  <div class="announce" role="alert">{#if fonts.error}<p class="error">{fonts.error}</p>{/if}</div>
  <p class="muted">{i18n.t("fonts.elsewhere")}</p>
  <div class="end">
    <button class="ghost" disabled={fonts.busy || !own} onclick={() => fonts.reset()}>{i18n.t("fonts.resetAll")}</button>
  </div>
  <div class="text ruler" aria-hidden="true" bind:this={ruler}>{#each "0123456789" as digit (digit)}<span>{digit.repeat(20)}</span>{/each}</div>
</section>

<style>
  .page {
    position: relative;
  }
  .font {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 0 14px;
    border-bottom: 1px solid var(--c-line);
  }
  h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }
  /* As in an overlay window: always dark. */
  .sample {
    padding: 10px 12px;
    overflow: hidden;
    background: var(--panel);
    border-radius: var(--corner);
    color: var(--text);
    font-size: 16px;
    overflow-wrap: anywhere;
  }
  .names {
    font-family: "Own names", var(--default-names);
    font-weight: 700;
  }
  .text {
    font-family: "Own digits", "Digits", "Own text", var(--default-text);
    font-variant-numeric: tabular-nums;
  }
  .choice {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .current {
    flex: 1 1 140px;
    min-width: 0;
    overflow-wrap: anywhere;
    font-weight: 500;
  }
  .error {
    color: var(--c-error);
    font-size: 13px;
  }
  .ruler {
    position: absolute;
    visibility: hidden;
    width: 0;
    height: 0;
    overflow: hidden;
    white-space: nowrap;
  }
</style>
