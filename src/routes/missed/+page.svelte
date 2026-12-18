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
    BANNER_SECONDS,
    MARKED_SECONDS,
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
  import "../../lib/overlay.css";

  const place = createPlacing("missed");
  const MIN = { width: 320, height: 60 };

  type Mode = "hidden" | "marked" | "back";
  let mode = $state<Mode>("hidden");
  let open = $state(false);
  let hovering = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seenMark: number | null = null;
  let seenBack: number | null = null;

  function hideAfter(seconds: number) {
    clearTimeout(timer);
    timer = setTimeout(() => {
      // Not while you are reading the list or have the mouse on it.
      if (open || hovering) return hideAfter(5);
      mode = "hidden";
    }, seconds * 1000);
  }

  function close() {
    clearTimeout(timer);
    mode = "hidden";
    open = false;
  }

  onMount(() => {
    const stopPlacing = place.start();
    const stopLive = live.start();
    const stopSettings = settings.start();
    return () => {
      clearTimeout(timer);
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
        hideAfter(MARKED_SECONDS);
      }
    } else if (away.state === "back" && away.backAt !== null && away.backAt !== seenBack) {
      seenBack = away.backAt;
      if (isRecent(away.backAt, now, BANNER_SECONDS)) {
        mode = "back";
        open = false;
        hideAfter(BANNER_SECONDS);
      }
    } else if (away.state === "off") {
      mode = "hidden";
    }
  });

  const rows = $derived(missedRows(away));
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

<main class="missed" data-tauri-drag-region style={fixed ? `font-size: ${fixed}px` : undefined}>
  {#if place.placing}
    <div class="bar">
      <span class="stripe"></span>
      <div class="text">
        <div class="title">{i18n.t("missed.example")}</div>
        <div class="sub">{i18n.t("missed.exampleSub")}</div>
      </div>
    </div>
  {:else if mode === "marked"}
    <div class="bar" data-no-unlock>
      <span class="stripe yellow"></span>
      <div class="text"><div class="title">{marked}</div></div>
      <button class="icon" aria-label={i18n.t("missed.close")} title={i18n.t("missed.close")} onclick={close}>✕</button>
    </div>
  {:else if mode === "back"}
    <div class="panel" data-no-unlock role="region" aria-label={i18n.t("window.missed")} onpointerenter={() => (hovering = true)} onpointerleave={() => (hovering = false)}>
      <div class="bar">
        <span class="stripe"></span>
        <div class="text">
          <div class="title">{titleLine(away, sum, i18n.t)}</div>
          <div class="sub">{summaryLine(sum, changes.gained, i18n.t)}</div>
        </div>
        {#if rows.length > 0}
          <button class="action" class:on={open} aria-expanded={open} onclick={() => (open = !open)}>{open ? i18n.t("missed.showLess") : i18n.t("missed.showAll")}</button>
        {/if}
        <button class="icon" aria-label={i18n.t("missed.close")} title={i18n.t("missed.close")} onclick={close}>✕</button>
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
    background: rgba(0, 0, 0, 0.004);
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
    outline: 2px solid #8fb0ee;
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
    font-size: 0.88em;
  }
  .action {
    flex: none;
    padding: 0.35em 0.7em;
    border: 1px solid #4f7fd6;
    border-radius: var(--corner);
    background: var(--message-blue);
    font-size: 0.85em;
  }
  .action.on {
    background: transparent;
    border-color: var(--hairline);
  }
  .icon {
    flex: none;
    padding: 0.3em 0.55em;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: transparent;
    color: var(--text-muted);
    font-size: 0.85em;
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
    grid-template-columns: 4.6em 1fr 1em;
    align-items: baseline;
    gap: 0.5em;
    width: 100%;
    padding: 0.4em 0.8em;
    border: 0;
    border-top: 1px solid var(--hairline);
    background: transparent;
    text-align: left;
    font-size: 0.9em;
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
    font-size: 0.9em;
    white-space: nowrap;
  }
  .line {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .play {
    color: var(--text-muted);
    font-size: 0.8em;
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
    font-size: 0.8em;
  }
</style>
