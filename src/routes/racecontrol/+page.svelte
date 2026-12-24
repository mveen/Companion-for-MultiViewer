<script lang="ts">
  import { onMount } from "svelte";
  import type { DisplayMessage } from "../../lib/coreTypes";
  import { DisplayQueue } from "../../lib/displayQueue";
  import { fitFontSize } from "../../lib/fit";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import { readableColour, segments, splitMessage } from "../../lib/rcm";
  import RcmIcon from "../../lib/RcmIcon.svelte";
  import { ICON_FOR, TILE_COLOUR } from "../../lib/rcmIcons";
  import { createPlacing } from "../../lib/placing.svelte";
  import PlacementFrame from "../../lib/PlacementFrame.svelte";
  import { settings } from "../../lib/settings.svelte";
  import { followsWindow } from "../../lib/textSize";
  import { minSize } from "../../lib/windows";
  import "../../lib/overlay.css";

  // A new message appears, stays for a few seconds and disappears again.
  // Several new messages are shown one after the other.
  let current = $state<DisplayMessage | null>(null);
  let visible = $state(false);

  const queue = new DisplayQueue<DisplayMessage>({
    showMs: () => settings.value.raceControlDisplaySeconds * 1000,
    gapMs: 500,
    maxQueued: 5,
    onChange: (message) => {
      if (message) current = message;
      visible = message !== null;
    },
  });

  // Placing mode (started from the configuration window): the window is clearly
  // visible and shows an example message; drag to move, drag the edges to resize,
  // Esc locks it. Otherwise it is invisible; a click on it unlocks it again.
  const place = createPlacing("racecontrol");
  const MIN = minSize("racecontrol");

  onMount(() => {
    const stopPlacing = place.start();
    const stopLive = live.start();
    const stopSettings = settings.start();
    const stopMessages = live.onRaceControl((message) => queue.push(message));
    return () => {
      stopPlacing();
      stopMessages();
      stopLive();
      stopSettings();
      queue.clear();
    };
  });

  const lines = $derived(
    place.placing
      ? [i18n.t("raceControl.example"), i18n.t("raceControl.exampleSub")]
      : current
        ? splitMessage(current.message)
        : [],
  );
  const tile = $derived(
    TILE_COLOUR[(place.placing || !current ? ICON_FOR.other : (ICON_FOR[current.kind] ?? ICON_FOR.other)).tone],
  );
  const lap = $derived(
    settings.value.raceControlShowLap && current && current.lap !== null
      ? i18n.t("raceControl.lap", { lap: current.lap })
      : "",
  );

  // Always two lines tall: the text is as large as the window allows, on the
  // lines given by the message. A wider or taller window gives bigger text.
  const LINE_HEIGHT = 1.15;
  const LINES = 2;
  let box: HTMLElement | undefined = $state();
  let text: HTMLElement | undefined = $state();

  const follows = $derived(followsWindow(settings.value.textFollowsWindow, "racecontrol"));

  function refit() {
    if (!box || !text) return;
    // Fixed text size: the message keeps the app's text size; a line that is too long ends in "…".
    if (!follows) {
      box.style.fontSize = `${settings.value.textSize}px`;
      return;
    }
    const room = box.clientHeight - 6;
    const size = fitFontSize({
      min: 9,
      max: Math.min(160, Math.floor(room / (LINES * LINE_HEIGHT))),
      fits: (px) => {
        box!.style.fontSize = `${px}px`;
        return text!.scrollWidth <= text!.clientWidth + 1;
      },
    });
    box.style.fontSize = `${size}px`;
  }

  $effect(() => {
    void current;
    void place.placing;
    void lap;
    void i18n.locale;
    void follows;
    void settings.value.textSize;
    refit();
  });

  $effect(() => {
    if (!box) return;
    const observer = new ResizeObserver(refit);
    observer.observe(box);
    // The fonts load the first time a message uses them: measure again when they have arrived.
    void document.fonts?.ready.then(refit);
    document.fonts?.addEventListener("loadingdone", refit);
    return () => {
      observer.disconnect();
      document.fonts?.removeEventListener("loadingdone", refit);
    };
  });
</script>

<main class="rc" class:fixed={!follows} data-tauri-drag-region bind:this={box}>
  <div class="bar" class:visible={visible || place.placing}>
    <span class="stripe"></span>
    <div class="text" bind:this={text}>
      {#if place.placing}
        {#each lines as line, i (i)}
          <div class="line">{line}</div>
        {/each}
      {:else if current}
        {#each lines as line, i (i)}
          <div class="line">
            {#if i === 0 && lap}<span class="lap">{lap}</span>{/if}
            {#each segments(line, current.drivers, current.kind === "penaltyServed") as part, n (n)}
              <span
                class:driver={!!part.colour}
                class:red={part.tone === "red"}
                class:orange={part.tone === "orange"}
                class:green={part.tone === "green"}
                style={part.colour ? `color: ${readableColour(part.colour)}` : undefined}
              >{part.text}</span>
            {/each}
          </div>
        {/each}
      {/if}
    </div>
    <span class="tile" style="background: {tile.background}">
      <RcmIcon kind={place.placing || !current ? "other" : current.kind} colour={tile.ink} knockout={tile.background} />
    </span>
  </div>
  {#if place.placing}
    <PlacementFrame name={i18n.t("window.racecontrol")} min={MIN} onfinish={place.finish} />
  {/if}
</main>

<style>
  .rc {
    position: relative;
    box-sizing: border-box;
    height: 100vh;
    /* Looks transparent while no message shows, but is solid enough to catch a click anywhere. */
    background: var(--see-through);
    color: var(--text);
    font-family: var(--font-ui);
    font-size: 16px;
  }
  .rc > * {
    pointer-events: none;
  }
  .bar {
    box-sizing: border-box;
    height: 100%;
    display: flex;
    align-items: stretch;
    background: var(--message-bg);
    border-radius: var(--corner);
    overflow: hidden;
    opacity: 0;
    transform: translateY(-0.3em);
    transition:
      opacity 0.35s ease,
      transform 0.35s ease;
  }
  .bar.visible {
    opacity: 1;
    transform: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .bar {
      transform: none;
    }
  }
  .stripe {
    flex: none;
    width: 0.3em;
    background: var(--f1-red);
  }
  .text {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    padding: 0 0.8em 0 0.7em;
    display: flex;
    flex-direction: column;
    justify-content: center;
    text-align: left;
    line-height: 1.15;
  }
  .line {
    white-space: nowrap;
    text-transform: uppercase;
  }
  .fixed .line {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .line:first-child {
    font-weight: 700;
    color: var(--text);
  }
  .line:nth-child(2) {
    font-size: var(--size-small);
    font-weight: 400;
    color: var(--text-soft);
  }
  .tile {
    flex: none;
    height: 100%;
    aspect-ratio: 1;
    box-sizing: border-box;
    padding: 0.35em;
    display: flex;
  }
  .lap {
    font-weight: 400;
    color: var(--text-soft);
    margin-right: 0.6em;
  }
  .driver {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 0.92em;
  }
  .red {
    color: var(--red-text);
  }
  .orange {
    color: var(--flag-yellow);
  }
  .green {
    color: var(--flag-green);
  }
</style>
