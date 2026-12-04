<script lang="ts">
  import { onMount } from "svelte";
  import { DisplayQueue } from "$lib/displayQueue";
  import { fitFontSize } from "$lib/fit";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live, type RaceControlMessage } from "$lib/live.svelte";
  import { readableColour, segments, splitMessage } from "$lib/rcm";
  import RcmIcon from "$lib/RcmIcon.svelte";
  import { createPlacing } from "$lib/placing.svelte";
  import PlacementFrame from "$lib/PlacementFrame.svelte";
  import { settings } from "$lib/settings.svelte";
  import "$lib/overlay.css";

  // A new message appears, stays for a few seconds and disappears again.
  // Several new messages are shown one after the other.
  let current = $state<RaceControlMessage | null>(null);
  let visible = $state(false);

  const queue = new DisplayQueue<RaceControlMessage>({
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
  const MIN = { width: 200, height: 28 };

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

  function refit() {
    if (!box || !text) return;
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
    refit();
  });

  $effect(() => {
    if (!box) return;
    const observer = new ResizeObserver(refit);
    observer.observe(box);
    void document.fonts?.ready.then(refit);
    return () => observer.disconnect();
  });
</script>

<main class="rc" data-tauri-drag-region bind:this={box}>
  <div class="content" class:visible={visible || place.placing}>
    {#if place.placing}
      <RcmIcon kind="other" />
      <div class="text" bind:this={text}>
        {#each lines as line}
          <div class="line">{line}</div>
        {/each}
      </div>
    {:else if current}
      <RcmIcon kind={current.kind} />
      <div class="text" bind:this={text}>
        {#each lines as line, i}
          <div class="line">
            {#if i === 0 && lap}<span class="lap">{lap}</span>{/if}
            {#each segments(line, current.drivers, current.kind === "penaltyServed") as part}
              <span
                class:red={part.tone === "red"}
                class:orange={part.tone === "orange"}
                class:green={part.tone === "green"}
                style={part.colour ? `color: ${readableColour(part.colour)}` : undefined}
              >{part.text}</span>
            {/each}
          </div>
        {/each}
      </div>
    {/if}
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
    padding: 3px 8px;
    border-radius: 8px;
    /* Looks transparent, but is just solid enough to catch a click anywhere. */
    background: rgba(0, 0, 0, 0.004);
    color: #fff;
    font-size: 16px;
  }
  .rc > * {
    pointer-events: none;
  }
  .content {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.45em;
    opacity: 0;
    transform: translateY(-0.3em);
    transition:
      opacity 0.35s ease,
      transform 0.35s ease;
  }
  .content.visible {
    opacity: 1;
    transform: none;
  }
  .text {
    /* Only as wide as the words, so icon and text are centred together. */
    flex: 0 1 auto;
    text-align: center;
    min-width: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    justify-content: center;
    font-weight: 800;
    line-height: 1.15;
    letter-spacing: 0.01em;
    word-spacing: 0.12em;
    color: #fff;
    /* A soft, subtle shadow, no outline around the letters. */
    text-shadow:
      0 0.04em 0.1em rgba(0, 0, 0, 0.7),
      0 0 0.2em rgba(0, 0, 0, 0.35);
  }
  .line {
    white-space: nowrap;
  }
  .lap {
    font-weight: 600;
    opacity: 0.85;
    margin-right: 0.6em;
  }
  .red {
    color: #ff4a4a;
  }
  .orange {
    color: #ffa726;
  }
  .green {
    color: #4cd964;
  }
</style>
