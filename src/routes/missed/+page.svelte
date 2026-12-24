<script lang="ts">
  // "What I missed" over the video. Invisible until you press "Step away" (a short
  // note that it was marked) and when you come back: one line with what you missed,
  // which opens into the full list. A click on a row rewinds every screen to it.
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { formatClock } from "../../lib/i18n/format";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import {
    MARKED_SECONDS,
    autoCloseSeconds,
    isRecent,
    missedRows,
    placeChanges,
    rowSegments,
    summarise,
    summaryLine,
    titleLine,
    type MissedRow,
  } from "../../lib/missed";
  import { createPlacing } from "../../lib/placing.svelte";
  import PlacementFrame from "../../lib/PlacementFrame.svelte";
  import { readableColour } from "../../lib/rcm";
  import { settings } from "../../lib/settings.svelte";
  import { shortcutLabel } from "../../lib/shortcuts";
  import { followsWindow } from "../../lib/textSize";
  import { minSize } from "../../lib/windows";
  import "../../lib/overlay.css";

  const place = createPlacing("missed");
  const MIN = minSize("missed");

  type Mode = "hidden" | "marked" | "back";
  let mode = $state<Mode>("hidden");
  let open = $state(false);
  let hovering = $state(false);
  /** Changes with every note or summary shown, so the countdown ring starts afresh. */
  let shown = $state(0);
  let seenMark: number | null = null;
  let seenBack: number | null = null;

  function close() {
    mode = "hidden";
    open = false;
    // The line is gone, so the mouse can no longer leave it.
    hovering = false;
  }

  onMount(() => {
    const stopPlacing = place.start();
    const stopLive = live.start();
    const stopSettings = settings.start();
    return () => {
      stopPlacing();
      stopLive();
      stopSettings();
    };
  });

  const away = $derived(live.away);

  // Show the note or the summary once per press; a window that opens a little
  // later (or reloads) still shows it if it is recent.
  $effect(() => {
    const now = Date.now();
    if (away.state === "away" && away.markedAt !== null && away.markedAt !== seenMark) {
      seenMark = away.markedAt;
      if (isRecent(away.markedAt, now, MARKED_SECONDS)) {
        mode = "marked";
        open = false;
        hovering = false;
        shown++;
      }
    } else if (away.state === "back" && away.backAt !== null && away.backAt !== seenBack) {
      seenBack = away.backAt;
      if (isRecent(away.backAt, now, autoCloseSeconds(missedRows(away).length))) {
        mode = "back";
        open = false;
        hovering = false;
        shown++;
      }
    } else if (away.state === "off") {
      mode = "hidden";
    }
  });

  const rows = $derived(missedRows(away));
  // The ring around ✕ fills up; when it is full, the line closes. It waits while the
  // list is open or the mouse moves over the line (a mouse that was already resting
  // where the line appears does not count, or it would never close).
  const seconds = $derived(mode === "marked" ? MARKED_SECONDS : autoCloseSeconds(rows.length));
  const waiting = $derived(open || hovering);
  const sum = $derived(summarise(away, rows));
  const changes = $derived(placeChanges(away, rows));
  const key = $derived(shortcutLabel(settings.value.shortcuts.away));
  const sync = $derived(live.sync);
  const canJump = $derived(
    live.connection?.kind === "connected" && !!sync && sync.state !== "noPlayers" && sync.state !== "offline" && !sync.live,
  );

  const marked = $derived.by(() => {
    const time = formatClock(away.markedAt ?? Date.now(), i18n.locale);
    if (!key) return i18n.t("missed.markedNoKey", { time });
    return away.sinceLap !== null
      ? i18n.t("missed.marked", { time, lap: away.sinceLap, key })
      : i18n.t("missed.markedNoLap", { time, key });
  });

  const fixed = $derived(followsWindow(settings.value.textFollowsWindow, "missed") ? null : settings.value.textSize);

  let busy = $state(false);
  let current = $state("");
  async function jump(r: MissedRow) {
    current = r.id;
    busy = true;
    const text = rowSegments(r, i18n.t).map((s) => s.text).join("");
    try {
      await invoke("jump_to", { at: r.at, before: settings.value.jumpSeconds, label: { text, lap: r.lap, tag: r.tag } });
    } catch (e) {
      console.error("jump_to", e);
    } finally {
      busy = false;
    }
  }
  async function back() {
    current = "";
    try {
      await invoke("jump_back");
    } catch (e) {
      console.error("jump_back", e);
    }
  }

  const rowTime = (r: MissedRow) => (r.lap !== null ? i18n.t("raceControl.lap", { lap: r.lap }) : formatClock(r.at, i18n.locale));
</script>

{#snippet closeButton()}
  <button class="icon" aria-label={i18n.t("missed.close")} title={i18n.t("missed.close")} onclick={close}>
    {#key shown}
      <svg class="ring" class:hidden={open} viewBox="0 0 36 36" aria-hidden="true">
        <circle class="track" cx="18" cy="18" r="16" />
        <circle
          class="fill"
          class:waiting
          cx="18"
          cy="18"
          r="16"
          style="animation-duration: {seconds}s"
          onanimationend={() => !open && close()}
        />
      </svg>
    {/key}
    <span class="x">✕</span>
  </button>
{/snippet}

<main class="missed" data-tauri-drag-region style={fixed ? `font-size: ${fixed}px` : undefined}>
  {#if place.placing}
    <div class="bar example">
      <span class="stripe"></span>
      <div class="text">
        <div class="title">{i18n.t("missed.example")}</div>
        <div class="sub">{i18n.t("missed.exampleSub")}</div>
      </div>
    </div>
  {:else if mode === "marked"}
    <div class="bar" data-no-unlock role="status" onpointermove={() => (hovering = true)} onpointerleave={() => (hovering = false)}>
      <span class="stripe yellow"></span>
      <div class="text"><div class="title">{marked}</div></div>
      {@render closeButton()}
    </div>
  {:else if mode === "back"}
    <div class="panel" data-no-unlock role="region" aria-label={i18n.t("window.missed")} onpointermove={() => (hovering = true)} onpointerleave={() => (hovering = false)}>
      <div class="bar">
        <span class="stripe"></span>
        <div class="text">
          <div class="title">{titleLine(away, sum, i18n.t)}</div>
          <div class="sub">{summaryLine(sum, changes.gained, i18n.t)}</div>
        </div>
        {#if rows.length > 0}
          <button class="action" class:on={open} aria-expanded={open} onclick={() => (open = !open)}>{open ? i18n.t("missed.showLess") : i18n.t("missed.showAll")}</button>
        {/if}
        {@render closeButton()}
      </div>
      {#if open}
        <ol class="list">
          {#each rows as r (r.id)}
            <li>
              <button class="row" class:current={current === r.id} disabled={!canJump || busy} title={i18n.t("moments.jump")} onclick={() => jump(r)}>
                <span class="time">{rowTime(r)}</span>
                <span class="line">
                  {#each rowSegments(r, i18n.t) as s, i (i)}
                    <span style={s.colour ? `color: ${readableColour(s.colour)}; font-weight: 700` : ""}>{s.text}</span>
                  {/each}
                </span>
                {#if canJump}<span class="play" aria-hidden="true">▶</span>{/if}
              </button>
            </li>
          {/each}
        </ol>
        <footer>
          <span>{canJump ? i18n.t("moments.hint", { n: settings.value.jumpSeconds }) : sync?.live ? i18n.t("moments.live") : i18n.t("moments.noPlayers")}</span>
          {#if sync?.canReturn}<button class="action" disabled={!canJump} onclick={back}>{i18n.t("moments.back")}</button>{/if}
        </footer>
      {/if}
    </div>
  {/if}
  {#if place.placing}
    <PlacementFrame name={i18n.t("window.missed")} min={MIN} onfinish={place.finish} />
  {/if}
</main>

<style>
  .missed {
    position: relative;
    box-sizing: border-box;
    height: 100vh;
    container-type: size;
    /* Looks transparent while nothing shows, but is solid enough to catch a click anywhere. */
    background: var(--see-through);
    color: var(--text);
    font-family: var(--font-ui);
    font-size: clamp(11px, 2.3cqw, 28px);
    overflow: hidden;
  }
  button {
    font: inherit;
    color: inherit;
    cursor: pointer;
  }
  button:disabled {
    cursor: default;
  }
  button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
  }
  .panel {
    display: flex;
    flex-direction: column;
    max-height: 100%;
    background: var(--message-bg);
    border-radius: var(--corner);
    overflow: hidden;
  }
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 0.6em;
    padding-right: 0.6em;
    background: var(--message-bg);
    border-radius: var(--corner);
    min-height: 3.2em;
  }
  .panel .bar {
    background: transparent;
  }
  /* Presses fall through to the window, so you can drag it by the example too. */
  .bar.example {
    pointer-events: none;
  }
  .stripe {
    align-self: stretch;
    flex: none;
    width: 0.3em;
    background: var(--f1-red);
  }
  .stripe.yellow {
    background: var(--alert-yellow);
  }
  .text {
    flex: 1;
    min-width: 0;
    padding: 0.45em 0 0.45em 0.4em;
  }
  .title {
    font-weight: 700;
  }
  .sub {
    margin-top: 0.15em;
    color: var(--text-soft);
    font-size: var(--size-small);
  }
  .action {
    flex: none;
    padding: 0.35em 0.7em;
    border: 1px solid var(--control-on);
    border-radius: var(--corner);
    background: var(--message-blue);
    font-size: var(--size-small);
  }
  .action.on {
    background: transparent;
    border-color: var(--hairline);
  }
  /* ✕ inside a ring that fills up until the line closes by itself. */
  .icon {
    position: relative;
    flex: none;
    width: 2.2em;
    height: 2.2em;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--text-soft);
    font-size: var(--size-small);
  }
  .icon:hover {
    color: var(--text);
  }
  .x {
    position: relative;
  }
  .ring {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    transform: rotate(-90deg);
  }
  .ring.hidden {
    visibility: hidden;
  }
  .ring circle {
    fill: none;
    stroke-width: 2.5;
  }
  .track {
    stroke: var(--hairline);
  }
  .fill {
    stroke: var(--text-soft);
    stroke-dasharray: 100.53;
    stroke-dashoffset: 100.53;
    animation-name: fill-up;
    animation-timing-function: linear;
    animation-fill-mode: forwards;
  }
  .fill.waiting {
    animation-play-state: paused;
  }
  /* Reduce motion: the ring fills in four calm steps. The animation stays, because its end closes the line. */
  @media (prefers-reduced-motion: reduce) {
    .fill {
      animation-timing-function: steps(4);
    }
  }
  @keyframes fill-up {
    to {
      stroke-dashoffset: 0;
    }
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    list-style: none;
    margin: 0;
    padding: 0;
    scrollbar-width: thin;
  }
  .row {
    display: grid;
    grid-template-columns: 5.2em 1fr 1em;
    align-items: baseline;
    gap: 0.5em;
    width: 100%;
    padding: 0.4em 0.8em;
    border: 0;
    border-top: 1px solid var(--hairline);
    background: transparent;
    text-align: left;
    font-size: var(--size-small);
  }
  .row:not(:disabled):hover {
    background: var(--panel-raised);
  }
  .row.current {
    box-shadow: inset 3px 0 0 var(--alert-yellow);
    background: var(--panel-raised);
  }
  .time {
    color: var(--text-muted);
    font-size: var(--size-small);
    white-space: nowrap;
  }
  .line {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .play {
    color: var(--text-muted);
    font-size: var(--size-label);
  }
  footer {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.8em;
    padding: 0.4em 0.8em;
    border-top: 1px solid var(--hairline);
    color: var(--text-muted);
    font-size: var(--size-label);
  }
</style>
