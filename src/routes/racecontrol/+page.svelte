<script lang="ts">
  import { onMount } from "svelte";
  import { fitFontSize } from "$lib/fit";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live } from "$lib/live.svelte";
  import { resizeGrip } from "$lib/resize";
  import { settings } from "$lib/settings.svelte";
  import { messageTone } from "$lib/tone";
  import "$lib/overlay.css";

  onMount(() => {
    const stopLive = live.start();
    const stopSettings = settings.start();
    return () => {
      stopLive();
      stopSettings();
    };
  });

  const connected = $derived(live.connection?.kind === "connected");
  const message = $derived(connected ? live.raceControl : null);
  const tone = $derived(message ? messageTone(message) : "neutral");
  const stale = $derived(message !== null && !live.raceControlFresh);

  const text = $derived.by(() => {
    if (connected) return message ? message.message : i18n.t("raceControl.empty");
    if (live.connection?.kind === "waitingForSession") return i18n.t("status.noSession");
    if (live.connection?.kind === "disconnected") return i18n.t("status.waiting");
    return i18n.t("status.connecting");
  });
  const lap = $derived(
    settings.value.raceControlShowLap && message && message.lap !== null
      ? i18n.t("raceControl.lap", { lap: message.lap })
      : "",
  );

  // The text is as large as the window allows, on at most 1 or 2 lines.
  // Make the window wider or taller and the text grows; a long message shrinks.
  const LINE_HEIGHT = 1.15;
  let box: HTMLElement | undefined = $state();
  let line: HTMLElement | undefined = $state();

  function refit() {
    if (!box || !line) return;
    const maxLines = settings.value.raceControlMaxLines;
    const room = box.clientHeight;
    const size = fitFontSize({
      min: 9,
      max: Math.min(160, Math.floor(room / LINE_HEIGHT)),
      fits: (px) => {
        box!.style.fontSize = `${px}px`;
        return (
          line!.scrollWidth <= line!.clientWidth + 1 &&
          line!.scrollHeight <= Math.min(room, maxLines * px * LINE_HEIGHT + 1)
        );
      },
    });
    box.style.fontSize = `${size}px`;
  }

  $effect(() => {
    // Refit whenever the text or the settings change.
    void text;
    void lap;
    void settings.value.raceControlMaxLines;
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

<main
  class="rc tone-{tone}"
  class:stale
  class:one-line={settings.value.raceControlMaxLines === 1}
  data-tauri-drag-region
  bind:this={box}
>
  <span class="marker"></span>
  <div class="line" bind:this={line}>
    {#if lap}<span class="lap">{lap}</span>{/if}{text}
  </div>
  <div class="grip" use:resizeGrip={{ width: 200, height: 28 }} aria-hidden="true"></div>
</main>

<style>
  .rc {
    --accent: #9a9aa4;
    position: relative;
    box-sizing: border-box;
    height: 100vh;
    display: flex;
    align-items: stretch;
    gap: 0.5em;
    padding: 2px 6px;
    border-radius: 8px;
    /* Fully transparent: the video shows through. */
    background: transparent;
    cursor: grab;
    color: #fff;
    font-size: 16px;
  }
  .rc > * {
    pointer-events: none;
  }
  /* While you hover, the edges of the window become visible so you can grab it. */
  .rc:hover {
    background: rgba(0, 0, 0, 0.35);
    outline: 1px dashed rgba(255, 255, 255, 0.6);
    outline-offset: -1px;
  }
  .marker {
    flex: none;
    width: 0.3em;
    align-self: center;
    height: 85%;
    margin-left: 0.12em;
    border-radius: 0.15em;
    background: var(--accent);
    /* Same outline as the text, so the colour also stands out on light video. */
    box-shadow: 0 0 0 0.06em rgba(0, 0, 0, 0.8);
  }
  .line {
    flex: 1;
    min-width: 0;
    align-self: center;
    font-size: inherit;
    font-weight: 800;
    line-height: 1.15;
    letter-spacing: 0.01em;
    overflow-wrap: normal;
    /* Legible on any picture: dark outline behind the letters plus a soft shadow. */
    color: #fff;
    -webkit-text-stroke: 0.17em rgba(0, 0, 0, 0.9);
    paint-order: stroke fill;
    text-shadow:
      0 0 0.12em rgba(0, 0, 0, 0.9),
      0 0.06em 0.25em rgba(0, 0, 0, 0.8);
  }
  .one-line .line {
    white-space: nowrap;
    overflow: hidden;
  }
  .lap {
    font-weight: 600;
    opacity: 0.85;
    margin-right: 0.6em;
  }
  .stale .marker {
    opacity: 0.45;
  }
  .grip {
    pointer-events: auto !important;
    position: absolute;
    right: 0;
    bottom: 0;
    width: 22px;
    height: 22px;
    cursor: nwse-resize;
    opacity: 0;
    border-radius: 0 0 8px 0;
    background: linear-gradient(
      135deg,
      transparent 55%,
      rgba(255, 255, 255, 0.85) 55%,
      rgba(255, 255, 255, 0.85) 65%,
      transparent 65%,
      transparent 75%,
      rgba(255, 255, 255, 0.85) 75%,
      rgba(255, 255, 255, 0.85) 85%,
      transparent 85%
    );
  }
  .rc:hover .grip {
    opacity: 1;
  }

  .tone-green {
    --accent: #2fb24c;
  }
  .tone-yellow {
    --accent: #f5c800;
  }
  .tone-orange {
    --accent: #f08a00;
  }
  .tone-red {
    --accent: #e0262f;
  }
  .tone-blue {
    --accent: #2f86f0;
  }
  .tone-bw {
    --accent: #ffffff;
  }
</style>
