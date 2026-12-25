<script lang="ts">
  // The page on your phone, served by Companion itself within your own network
  // (src-tauri/src/phone.rs). One screen: swipe between four pages, with the buttons
  // always under your thumb. On its side two pages show next to each other.
  import "../../lib/theme.css";
  import "@fontsource/lexend/latin-400.css";
  import "@fontsource/lexend/latin-500.css";
  import "@fontsource/lexend/latin-700.css";
  import { onMount } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import Icon from "../../lib/config/Icon.svelte";
  import { clickWith } from "../../lib/driverName";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import { fromHomeScreen, onApple } from "../../lib/phone/apple";
  import { Awake } from "../../lib/phone/awake";
  import AwayView from "../../lib/phone/AwayView.svelte";
  import BattlesView from "../../lib/phone/BattlesView.svelte";
  import DriverView from "../../lib/phone/DriverView.svelte";
  import { PHONE_ICONS } from "../../lib/phone/icons";
  import { link } from "../../lib/phone/link.svelte";
  import MomentsView from "../../lib/phone/MomentsView.svelte";
  import MorePanel from "../../lib/phone/MorePanel.svelte";
  import { session } from "../../lib/phone/session.svelte";
  import StrategyView from "../../lib/phone/StrategyView.svelte";
  import { formatRemaining } from "../../lib/sectors";
  import type { MomentFilter } from "../../lib/race";
  import { trackTone } from "../../lib/tone";
  import { waitingKey } from "../../lib/windowData";

  const PAGES = 4;

  let more = $state(false);
  let filter = $state<MomentFilter | "missed">("all");
  let pager = $state<HTMLElement>();
  let at = $state(0);

  const field = $derived(session.field);
  const waiting = $derived(waitingKey(live.connection, !!field && field.cars.length > 0));
  const progress = $derived(
    field?.race && field.lap !== null && field.totalLaps !== null
      ? i18n.t("driver.lap", { lap: field.lap, total: field.totalLaps })
      : live.connection?.kind === "connected"
        ? formatRemaining(live.remaining)
        : "",
  );
  const track = $derived(waiting ? null : (live.snapshot?.track ?? null));
  const video = $derived(link.state !== "connected" ? i18n.t("status.connecting") : live.stalled ? i18n.t("panel.stalled") : !session.video ? i18n.t("phone.noVideo") : i18n.t(live.sync?.live ? "phone.live" : "phone.replay"));
  const away = $derived(live.away.state === "away");

  function onscroll() {
    if (pager) at = Math.round((pager.scrollLeft / Math.max(1, pager.scrollWidth)) * PAGES);
  }
  function show(page: number) {
    pager?.scrollTo({ left: (pager.scrollWidth / PAGES) * page, behavior: prefersReducedMotion.current ? "auto" : "smooth" });
  }
  function cameBack() {
    more = false;
    filter = "missed";
    // The pages are only there again after the "away" screen has gone.
    setTimeout(() => show(PAGES - 1), 50);
  }

  const screen = new Awake();
  function touched() {
    if (link.saved.awake && link.state !== "unpaired") void screen.on();
  }
  function awake(on: boolean) {
    link.save({ awake: on });
    if (on) void screen.on();
    else screen.off();
  }

  onMount(() => {
    // Until the Mac says which language it uses.
    if (!localStorage.getItem("companion.locale")) i18n.setLocale(navigator.language);
    clickWith((number) => void link.act({ do: "click", number }));
    const stop = link.start();
    return () => {
      stop();
      screen.off();
    };
  });
</script>

<svelte:head>
  <meta name="theme-color" content="#262734" />
  {#if onApple()}
    <!-- For the icon on the home screen of an iPhone: opens without the bars of Safari. -->
    <meta name="apple-mobile-web-app-capable" content="yes" />
    <meta name="apple-mobile-web-app-title" content="Companion" />
    <meta name="apple-mobile-web-app-status-bar-style" content="black" />
    <link rel="apple-touch-icon" href="/app-icon.png" />
  {/if}
</svelte:head>

<svelte:document onclick={touched} />

<main>
  {#if link.state === "unpaired"}
    <div class="centre">
      <Icon d={PHONE_ICONS.mobile} size={48} />
      <h1>{i18n.t("phone.unpairedTitle")}</h1>
      <p>{i18n.t("phone.unpaired")}</p>
      {#if onApple() && fromHomeScreen()}<p>{i18n.t("phone.unpairedHome")}</p>{/if}
    </div>
  {:else if !link.seen}
    <div class="centre">
      <h1>{i18n.t("status.connecting")}</h1>
      <p>{i18n.t("phone.noAnswer")}</p>
    </div>
  {:else if away}
    <AwayView onback={cameBack} />
    {#if link.state !== "connected"}<p class="note bad" role="status">{i18n.t("status.connecting")}</p>{/if}
  {:else}
    <header>
      {#if progress}<b>{progress}</b>{/if}
      {#if track && track !== "unknown"}<span class="track {trackTone(track)}">{i18n.t(`track.${track}`)}</span>{/if}
      <span class={["video", { bad: link.state !== "connected" || live.stalled }]}>{video}</span>
    </header>

    <div class="body">
      <div class="view">
        {#if waiting}
          <div class="centre"><p>{i18n.t(waiting)}</p></div>
        {:else}
          <div class="pager" bind:this={pager} {onscroll}>
            <section><DriverView /></section>
            <section><BattlesView /></section>
            <section><StrategyView /></section>
            <section><MomentsView bind:filter /></section>
          </div>
          <nav aria-label={i18n.t("phone.pages")}>
            {#each ["window.driver", "window.battles", "phone.strategy", "window.moments"] as const as name, i (name)}
              <button aria-label={i18n.t(name)} aria-current={at === i ? "page" : undefined} onclick={() => show(i)}><i></i></button>
            {/each}
          </nav>
        {/if}
        {#if link.note}<p class={["note", { bad: link.note.bad }]} role="status">{link.note.text}</p>{/if}
        {#if more}<MorePanel onclose={() => (more = false)} onawake={awake} />{/if}
      </div>

      <div class="buttons">
        <button aria-label={i18n.t("shortcuts.action.back")} disabled={!session.canJump} onclick={() => link.act({ do: "back" })}><Icon d={PHONE_ICONS.back10} size={30} /></button>
        <button class="main" aria-label={i18n.t(session.paused ? "phone.play" : "phone.pause")} disabled={!session.video || link.busy === "pauseAll"} onclick={() => link.act({ do: "pauseAll" })}>
          <Icon d={session.paused ? PHONE_ICONS.play : PHONE_ICONS.pause} size={32} />
        </button>
        <button aria-label={i18n.t("shortcuts.action.forward")} disabled={!session.canJump} onclick={() => link.act({ do: "forward" })}><Icon d={PHONE_ICONS.forward10} size={30} /></button>
        <button aria-label={i18n.t("phone.more")} aria-expanded={more} onclick={() => (more = !more)}><Icon d={PHONE_ICONS.dots} size={30} /></button>
      </div>
    </div>
  {/if}
</main>

<style>
  :global(html, body) {
    margin: 0;
    height: 100%;
    overflow: hidden;
    overscroll-behavior: none;
    background: var(--panel);
  }
  main {
    display: flex;
    flex-direction: column;
    height: 100dvh;
    box-sizing: border-box;
    padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);
    background: var(--panel);
    color: var(--text);
    /* Narrower than the font of the windows: a phone has less room. */
    --font-ui: "Digits", "Lexend", system-ui, sans-serif;
    font: 16px/1.4 var(--font-ui);
    /* An iPhone only counts a touch next to a button when the place looks clickable. */
    cursor: pointer;
    touch-action: manipulation;
    -webkit-tap-highlight-color: transparent;
    -webkit-user-select: none;
    user-select: none;
  }
  main :global(h2) {
    margin: 0 0 8px;
    color: var(--text-muted);
    font: 500 12px/1.4 var(--font-ui);
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  main :global(ul) {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  main :global(.muted) {
    color: var(--text-muted);
  }
  main :global(button:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  header {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 10px;
    padding: 12px 18px;
    background: var(--panel-raised);
  }
  .track {
    padding: 1px 8px;
    border-radius: var(--corner);
    background: var(--hairline);
    font-size: 12px;
    font-weight: 700;
    text-transform: uppercase;
  }
  .track.green {
    background: var(--flag-green);
    color: var(--ink);
  }
  .track.yellow,
  .track.orange {
    background: var(--flag-yellow);
    color: var(--ink);
  }
  .track.red {
    background: var(--flag-red);
  }
  .video {
    margin-left: auto;
    color: var(--text-soft);
    font-size: 13px;
  }
  .video.bad {
    color: var(--bad);
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .view {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .pager {
    flex: 1;
    min-height: 0;
    display: flex;
    overflow-x: auto;
    scroll-snap-type: x mandatory;
    scrollbar-width: none;
  }
  .pager section {
    flex: 0 0 100%;
    box-sizing: border-box;
    overflow-y: auto;
    padding: 16px 18px 8px;
    scroll-snap-align: start;
    scrollbar-width: none;
  }
  nav {
    display: flex;
    justify-content: center;
  }
  nav button {
    display: grid;
    place-items: center;
    width: 48px;
    height: 32px;
    border: 0;
    background: none;
  }
  nav i {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--hairline);
  }
  nav [aria-current] i {
    background: var(--text);
  }
  .buttons {
    display: grid;
    grid-template-columns: 1fr 1.6fr 1fr 1fr;
    gap: 10px;
    padding: 14px 18px;
    border-top: 1px solid var(--hairline);
    background: var(--panel-raised);
  }
  .buttons button {
    display: grid;
    place-items: center;
    min-height: 60px;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: var(--panel);
    color: var(--text);
  }
  .buttons button:active {
    background: var(--hairline);
  }
  .buttons .main {
    border-color: var(--control-on);
    background: var(--message-blue);
  }
  .buttons button:disabled {
    color: var(--text-muted);
    opacity: 0.5;
  }
  .note {
    position: absolute;
    right: 18px;
    bottom: 12px;
    left: 18px;
    z-index: 2;
    margin: 0;
    padding: 12px 14px;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: var(--panel-raised);
  }
  .note.bad {
    border-color: var(--bad);
  }
  .centre {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 24px;
    text-align: center;
  }
  .centre h1 {
    margin: 0;
    font: 700 20px/1.3 var(--font-display);
  }
  .centre p {
    margin: 0;
    max-width: 36ch;
    color: var(--text-soft);
  }
  @media (orientation: landscape) {
    header {
      padding: 6px 18px;
    }
    .body {
      flex-direction: row;
    }
    .pager section {
      flex-basis: 50%;
      padding: 10px 18px;
    }
    nav {
      position: absolute;
      right: 0;
      bottom: 0;
      left: 0;
      height: 0;
      align-items: flex-end;
    }
    nav button {
      height: 20px;
    }
    .buttons {
      grid-template-columns: 1fr;
      grid-template-rows: 1.4fr 1fr 1fr 1fr;
      width: 92px;
      box-sizing: border-box;
      gap: 8px;
      padding: 10px;
      border-top: 0;
      border-left: 1px solid var(--hairline);
    }
    .buttons button {
      min-height: 48px;
    }
    .buttons .main {
      order: -1;
    }
  }
</style>
