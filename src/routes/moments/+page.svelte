<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { driverRow, clickedOf } from "../../lib/driverName";
  import { formatClock } from "../../lib/i18n/format";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { filterMoments, MOMENT_FILTERS, type Moment, type MomentFilter } from "../../lib/race";
  import { missedRows, momentText, placeChanges, rowDrivers, rowSegments, type MissedRow } from "../../lib/missed";
  import { shortcutLabel } from "../../lib/shortcuts";
  import { segments } from "../../lib/rcm";
  import { readableColour } from "../../lib/rcm";
  import { settings } from "../../lib/settings.svelte";
  import { waitingKey } from "../../lib/windowData";
  import { minSize } from "../../lib/windows";

  const MIN = minSize("moments");
  const FILTER_KEY = "companion.momentsFilter";

  type View = MomentFilter | "missed";

  function savedFilter(): View {
    try {
      const saved = localStorage.getItem(FILTER_KEY);
      if (saved === "missed") return "missed";
      return MOMENT_FILTERS.find((f) => f === saved) ?? "all";
    } catch {
      return "all";
    }
  }

  let filter = $state<View>(savedFilter());
  let busy = $state(false);
  let failed = $state(false);
  let current = $state("");

  function choose(next: View) {
    filter = next;
    try {
      localStorage.setItem(FILTER_KEY, next);
    } catch {
      /* the choice just does not survive a restart */
    }
  }

  const connected = $derived(live.connection?.kind === "connected");
  const mine = $derived(settings.value.drivers.filter(Boolean));
  const rows = $derived(filter === "missed" ? [] : filterMoments(live.moments, filter, mine));

  // ---- What I missed: between "Step away" and "I'm back" (missed.ts) ----
  const away = $derived(live.away);
  const hasMissed = $derived(away.state === "back");
  const missed = $derived(filter === "missed" ? missedRows(away) : []);
  const changes = $derived(filter === "missed" ? placeChanges(away, missed) : { gained: [], lost: [] });
  const awayKey = $derived(shortcutLabel(settings.value.shortcuts.away));
  let lastBack: number | null = null;
  // Coming back opens the list of what you missed.
  $effect(() => {
    const at = away.state === "back" ? away.backAt : null;
    if (at !== null && at !== lastBack) {
      if (lastBack !== null || Date.now() - at < 60_000) choose("missed");
      lastBack = at;
    }
  });
  // Without a period to show (new session, app restarted), the list falls back to All.
  $effect(() => {
    if (filter === "missed" && away.state === "off") filter = "all";
  });
  let toggling = $state(false);
  async function toggleAway() {
    toggling = true;
    try {
      await invoke("toggle_away");
    } catch (e) {
      console.error("toggle_away", e);
    } finally {
      toggling = false;
    }
  }
  const sync = $derived(live.sync);
  const noPlayers = $derived(!sync || sync.state === "noPlayers" || sync.state === "offline");
  const canJump = $derived(connected && !noPlayers && !sync?.live);

  const message = $derived.by(() => {
    if (filter === "missed") return missed.length === 0 ? i18n.t("missed.empty") : "";
    const key = waitingKey(live.connection, true);
    if (key && live.moments.length === 0) return i18n.t(key);
    if (filter === "mine" && mine.length === 0) return i18n.t("moments.mineEmpty");
    return rows.length === 0 ? i18n.t("moments.empty") : "";
  });

  const status = $derived.by(() => {
    if (busy) return i18n.t("moments.busy");
    if (away.state === "away") {
      return away.sinceLap !== null
        ? i18n.t("moments.awaySince", { lap: away.sinceLap })
        : i18n.t("moments.awaySinceTime", { time: formatClock(away.markedAt ?? Date.now(), i18n.locale) });
    }
    if (failed) return i18n.t("moments.failed");
    if (noPlayers) return i18n.t("moments.noPlayers");
    if (sync?.live) return i18n.t("moments.live");
    return i18n.t("moments.hint", { n: settings.value.jumpSeconds });
  });

  async function run(command: "jump_to" | "jump_back", args: Record<string, unknown>) {
    busy = true;
    failed = false;
    try {
      await invoke(command, args);
    } catch (e) {
      console.error(command, e);
      failed = true;
      current = "";
    } finally {
      busy = false;
    }
  }

  function jump(m: Moment) {
    current = m.id;
    // The message is sent along for the log (jumps.log).
    const label = { text: line(m), lap: m.lap, tag: m.tag };
    void run("jump_to", { at: m.at, before: settings.value.jumpSeconds, label });
  }

  function back() {
    current = "";
    void run("jump_back", {});
  }

  const time = (m: Moment) =>
    m.lap !== null
      ? i18n.t("raceControl.lap", { lap: m.lap })
      : formatClock(m.at, i18n.locale);

  const line = (m: Moment) => momentText(m, i18n.t);

  function jumpRow(r: MissedRow) {
    current = r.id;
    const text = rowSegments(r, i18n.t).map((s) => s.text).join("");
    void run("jump_to", { at: r.at, before: settings.value.jumpSeconds, label: { text, lap: r.lap, tag: r.tag } });
  }

  const rowTime = (r: MissedRow) => (r.lap !== null ? i18n.t("raceControl.lap", { lap: r.lap }) : formatClock(r.at, i18n.locale));
  const awayHint = $derived(awayKey ? i18n.t("moments.stepAwayHint", { key: awayKey }) : i18n.t("moments.stepAwayNoKey"));
</script>

<Panel label="moments" name={i18n.t("window.moments")} min={MIN} scale={[34, 20]} interactive>
  <nav data-no-unlock>
    {#each MOMENT_FILTERS as f (f)}
      <button class={{ on: filter === f }} aria-pressed={filter === f} onclick={() => choose(f)}>{i18n.t(`moments.${f}`)}</button>
    {/each}
    {#if hasMissed}
      <button class={["missed", { on: filter === "missed" }]} aria-pressed={filter === "missed"} onclick={() => choose("missed")}>{i18n.t("moments.missed")}</button>
    {/if}
    <button class={["away", { active: away.state === "away" }]} disabled={toggling} title={awayHint} onclick={toggleAway}>
      {away.state === "away" ? i18n.t("moments.imBack") : i18n.t("moments.stepAway")}{#if awayKey}<kbd>{awayKey}</kbd>{/if}
    </button>
  </nav>
  {#if filter === "missed" && (changes.gained.length > 0 || changes.lost.length > 0)}
    <div class="places" data-no-unlock>
      <span class="label">{away.sinceLap !== null ? i18n.t("missed.positions", { lap: away.sinceLap }) : i18n.t("missed.positionsTime", { time: formatClock(away.markedAt ?? 0, i18n.locale) })}</span>
      <span class="changes">
        {#each changes.gained as c (c.number)}
          <span class="change"><b style="color: {readableColour(c.colour)}">{c.tla}</b> <span class="up">▲{c.delta}</span></span>
        {/each}
        {#each changes.lost as c (c.number)}
          <span class="change"><b style="color: {readableColour(c.colour)}">{c.tla}</b> {#if c.delta === null}<span class="down">{i18n.t("missed.out")}</span>{:else}<span class="down">▼{-c.delta}</span>{/if}{#if c.pitted}<span class="note">{i18n.t("missed.pitted")}</span>{/if}</span>
        {/each}
      </span>
    </div>
  {/if}
  {#if message}
    <p class="empty">{message}</p>
  {:else if filter === "missed"}
    <ol data-no-unlock>
      {#each missed as r (r.id)}
        {const lit = $derived(clickedOf(rowDrivers(r)))}
        <li {...driverRow(lit?.number, lit?.colour)}>
          <button class={["row", { current: current === r.id }]} disabled={!canJump || busy} title={i18n.t("moments.jump")} onclick={() => jumpRow(r)}>
            <span class="time">{rowTime(r)}</span>
            <span class="tag {r.tag}">{i18n.t(`tag.${r.tag}`)}</span>
            <span class="text">
              {#each rowSegments(r, i18n.t) as s, i (i)}
                <span style={s.colour ? `color: ${readableColour(s.colour)}; font-weight: 700` : ""}>{s.text}</span>
              {/each}
            </span>
            {#if canJump}<span class="play" aria-hidden="true">▶</span>{/if}
          </button>
        </li>
      {/each}
    </ol>
  {:else}
    <ol data-no-unlock>
      {#each rows as m (m.id)}
        {const lit = $derived(clickedOf(m.drivers))}
        <li {...driverRow(lit?.number, lit?.colour)}>
          <button class={["row", { current: current === m.id }]} disabled={!canJump || busy} title={i18n.t("moments.jump")} onclick={() => jump(m)}>
            <span class="time">{time(m)}</span>
            <span class="tag {m.tag}">{i18n.t(`tag.${m.tag}`)}</span>
            <span class="text">
              {#each segments(line(m), m.drivers, m.tag === "served") as s, i (i)}
                <span style={s.colour ? `color: ${readableColour(s.colour)}; font-weight: 700` : ""}>{s.text}</span>
              {/each}
            </span>
            {#if canJump}<span class="play" aria-hidden="true">▶</span>{/if}
          </button>
        </li>
      {/each}
    </ol>
  {/if}
  <footer data-no-unlock>
    <span class={{ warn: failed }}>{status}</span>
    {#if sync?.canReturn}
      <button disabled={!canJump || busy} onclick={back}>{i18n.t("moments.back")}</button>
    {/if}
  </footer>
</Panel>

<style>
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
  nav {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4em;
    padding: 0.5em 0.8em;
    cursor: default;
  }
  nav button,
  footer button {
    padding: 0.3em 0.7em;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: transparent;
    font-size: var(--size-small);
  }
  nav button.on {
    border-color: var(--control-on);
    background: var(--message-blue);
  }
  /* "What I missed" stands out: yellow, like a flag you should look at. */
  nav button.missed {
    border-color: var(--alert-yellow);
    color: var(--alert-yellow);
  }
  nav button.missed.on {
    background: var(--alert-yellow);
    color: var(--ink);
    font-weight: 700;
  }
  nav button.away {
    margin-left: auto;
    display: inline-flex;
    align-items: baseline;
    gap: 0.5em;
  }
  nav button.away.active {
    border-color: var(--alert-yellow);
    background: var(--panel-raised);
  }
  kbd {
    font: inherit;
    color: var(--text-muted);
  }
  .places {
    margin: 0 0.8em 0.5em;
    padding: 0.4em 0.6em;
    background: var(--panel-raised);
    font-size: var(--size-small);
    line-height: 1.6;
    cursor: default;
  }
  .places .label {
    display: block;
    color: var(--text-muted);
    font-size: var(--size-small);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .changes {
    display: flex;
    flex-wrap: wrap;
    column-gap: 1em;
  }
  .change {
    white-space: nowrap;
  }
  .up {
    color: #4fd67f;
  }
  .down {
    color: #ff6b6b;
  }
  .note {
    margin-left: 0.3em;
    color: var(--text-muted);
  }
  ol {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    list-style: none;
    margin: 0;
    padding: 0;
    cursor: default;
  }
  .row {
    display: grid;
    grid-template-columns: 4.8em 5.6em 1fr 1em;
    align-items: baseline;
    gap: 0.5em;
    width: 100%;
    padding: 0.5em 0.8em;
    border: 0;
    border-top: 1px solid var(--hairline);
    background: transparent;
    text-align: left;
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
  .tag {
    justify-self: start;
    padding: 0 0.4em;
    border-radius: var(--corner);
    background: var(--panel-raised);
    border: 1px solid var(--hairline);
    font-size: var(--size-label);
    font-weight: 700;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .tag.stop,
  .tag.penalty {
    border-color: var(--flag-red);
    background: var(--flag-red);
    color: var(--text);
  }
  .tag.flag,
  .tag.safetyCar {
    border-color: var(--flag-yellow);
    background: var(--flag-yellow);
    color: var(--ink);
  }
  .tag.overtake {
    border-color: var(--flag-blue);
    background: var(--flag-blue);
    color: var(--text);
  }
  .tag.pit {
    border-color: var(--text-soft);
    background: var(--text-soft);
    color: var(--ink);
  }
  .tag.served {
    border-color: var(--flag-green);
    background: var(--flag-green);
    color: var(--ink);
  }
  .text {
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
    margin-top: auto;
    padding: 0.5em 0.8em;
    border-top: 1px solid var(--hairline);
    background: var(--panel-raised);
    color: var(--text-muted);
    font-size: var(--size-small);
    cursor: default;
  }
  footer button {
    flex: none;
    color: var(--text);
    font-size: 1em;
  }
  .warn {
    color: var(--alert-yellow);
  }
</style>
