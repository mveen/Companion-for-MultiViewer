<script lang="ts">
  // Behind "…": the buttons you need less often.
  import type { MessageKey } from "../i18n/core";
  import { i18n } from "../i18n/i18n.svelte";
  import Icon from "../config/Icon.svelte";
  import { live } from "../live.svelte";
  import { readableColour } from "../rcm";
  import { fromHomeScreen, onApple } from "./apple";
  import { PHONE_ICONS } from "./icons";
  import { link } from "./link.svelte";
  import { session } from "./session.svelte";

  let { onclose, onawake }: { onclose: () => void; onawake: (on: boolean) => void } = $props();

  const redFlag = $derived(live.snapshot?.track === "red");
  const director = $derived(link.directorOpen ? link.director : null);

  /** Closes the panel when it worked, so you see the result. */
  async function run(act: Parameters<typeof link.act>[0]) {
    if (await link.act(act)) onclose();
  }
  async function fullScreen() {
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await document.documentElement.requestFullscreen();
    } catch {
      /* this browser cannot */
    }
    onclose();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />
<button class="shade" aria-label={i18n.t("missed.close")} onclick={onclose}></button>
<div class="more" role="dialog" aria-label={i18n.t("phone.more")}>
  <button class="close" aria-label={i18n.t("missed.close")} onclick={onclose}><Icon d={PHONE_ICONS.down} size={24} /></button>

  <h2>{i18n.t("phone.jump")}</h2>
  <div class="two">
    <button disabled={!session.canJump || !redFlag} onclick={() => run({ do: "skipRedFlag" })}>
      <Icon d={PHONE_ICONS.flagOff} size={24} /><span>{i18n.t("shortcuts.action.skipRedFlag")}</span>
    </button>
    <button disabled={!live.sync?.canReturn} onclick={() => run({ do: "return" })}>
      <Icon d={PHONE_ICONS.undo} size={24} /><span>{i18n.t("moments.back")}</span>
    </button>
  </div>
  {#if session.canJump && !redFlag}<p class="muted">{i18n.t("phone.redFlagHint")}</p>{/if}

  {#if director}
    <h2>{i18n.t("window.director")}</h2>
    {#if director.tla}
      <p class="now"><b style="color: {director.colour ? readableColour(director.colour) : 'inherit'}">{director.tla}</b> {director.reason ? i18n.t(director.reason.key as MessageKey, director.reason.params) : ""}</p>
    {/if}
    <div class="two">
      <button aria-pressed={director.held} onclick={() => link.act({ do: "directorHold", on: !director.held })}>
        <Icon d={PHONE_ICONS.lock} size={24} /><span>{i18n.t(director.held ? "director.release" : "phone.hold")}</span>
      </button>
      <button disabled={!director.canNext} onclick={() => link.act({ do: "directorNext" })}>
        <Icon d={PHONE_ICONS.next} size={24} /><span>{i18n.t("director.next")}</span>
      </button>
    </div>
  {/if}

  <h2>{i18n.t("phone.leave")}</h2>
  <button onclick={() => run({ do: "away" })}><Icon d={PHONE_ICONS.walk} size={24} /><span>{i18n.t("moments.stepAway")}</span></button>

  <h2>{i18n.t("phone.thisPhone")}</h2>
  <div class="two">
    <button role="switch" aria-checked={link.saved.awake} onclick={() => onawake(!link.saved.awake)}>
      <Icon d={PHONE_ICONS.mobile} size={24} /><span>{i18n.t(link.saved.awake ? "phone.awakeOn" : "phone.awakeOff")}</span>
    </button>
    {#if document.fullscreenEnabled}
      <button onclick={fullScreen}><Icon d={PHONE_ICONS.maximize} size={24} /><span>{i18n.t("phone.fullScreen")}</span></button>
    {/if}
  </div>
  {#if !document.fullscreenEnabled && onApple() && !fromHomeScreen()}<p class="muted">{i18n.t("phone.homeHint")}</p>{/if}
</div>

<style>
  .shade {
    position: absolute;
    inset: 0;
    border: 0;
    background: rgb(0 0 0 / 0.55);
  }
  .more {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    max-height: 100%;
    box-sizing: border-box;
    overflow-y: auto;
    padding: 0 18px 18px;
    border-top: 2px solid var(--hairline);
    background: var(--panel);
    animation: up 0.18s ease-out;
  }
  @keyframes up {
    from {
      transform: translateY(30%);
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .more {
      animation: none;
    }
  }
  .more button:not(.close) {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    width: 100%;
    min-height: 56px;
    padding: 6px 10px;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: var(--panel-raised);
    color: var(--text);
    font: inherit;
    font-size: 14px;
  }
  .more button:not(.close):disabled {
    color: var(--text-muted);
    opacity: 0.6;
  }
  .more button[aria-pressed="true"],
  .more button[aria-checked="true"] {
    border-color: var(--control-on);
    background: var(--message-blue);
  }
  .more button :global(svg) {
    flex: none;
  }
  .close {
    display: grid;
    place-items: center;
    width: 100%;
    height: 48px;
    border: 0;
    background: none;
    color: var(--text-soft);
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .more h2 {
    margin: 18px 0 8px;
  }
  .more .close + h2 {
    margin-top: 0;
  }
  .now {
    margin: 0 0 8px;
  }
  .muted {
    margin: 8px 0 0;
  }
</style>
