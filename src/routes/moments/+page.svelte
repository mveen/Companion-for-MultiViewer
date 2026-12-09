<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { filterMoments, MOMENT_FILTERS, type Moment, type MomentFilter } from "../../lib/race";
  import { segments, splitMessage } from "../../lib/rcm";
  import { readableColour } from "../../lib/rcm";
  import { settings } from "../../lib/settings.svelte";
  import { waitingKey } from "../../lib/windowData";

  const MIN = { width: 300, height: 220 };
  const FILTER_KEY = "companion.momentsFilter";

  function savedFilter(): MomentFilter {
    try {
      const saved = localStorage.getItem(FILTER_KEY);
      return MOMENT_FILTERS.find((f) => f === saved) ?? "all";
    } catch {
      return "all";
    }
  }

  let filter = $state<MomentFilter>(savedFilter());
  let busy = $state(false);
  let failed = $state(false);
  let current = $state("");

  function choose(next: MomentFilter) {
    filter = next;
    try {
      localStorage.setItem(FILTER_KEY, next);
    } catch {
      /* the choice just does not survive a restart */
    }
  }

  const connected = $derived(live.connection?.kind === "connected");
  const mine = $derived(settings.value.drivers.filter(Boolean));
  const rows = $derived(filterMoments(live.moments, filter, mine));
  const sync = $derived(live.sync);
  const noPlayers = $derived(!sync || sync.state === "noPlayers" || sync.state === "offline");
  const canJump = $derived(connected && !noPlayers && !sync?.live);

  const message = $derived.by(() => {
    const key = waitingKey(live.connection, true);
    if (key && live.moments.length === 0) return i18n.t(key);
    if (filter === "mine" && mine.length === 0) return i18n.t("moments.mineEmpty");
    return rows.length === 0 ? i18n.t("moments.empty") : "";
  });

  const status = $derived.by(() => {
    if (busy) return i18n.t("moments.busy");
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
    // De melding gaat mee voor het logboek (jumps.log).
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
      : new Date(m.at).toLocaleTimeString(i18n.locale, { hour: "2-digit", minute: "2-digit" });

  const line = (m: Moment) =>
    m.detected ? i18n.t("moments.stopped", { name: m.text }) : splitMessage(m.text).join(" – ");
</script>

<Panel label="moments" name={i18n.t("window.moments")} min={MIN} scale={[34, 20]} interactive>
  <nav data-no-unlock>
    {#each MOMENT_FILTERS as f (f)}
      <button class:on={filter === f} aria-pressed={filter === f} onclick={() => choose(f)}>{i18n.t(`moments.${f}`)}</button>
    {/each}
  </nav>
  {#if message}
    <p class="empty">{message}</p>
  {:else}
    <ol data-no-unlock>
      {#each rows as m (m.id)}
        <li>
          <button class="row" class:current={current === m.id} disabled={!canJump || busy} title={i18n.t("moments.jump")} onclick={() => jump(m)}>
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
    <span class:warn={failed}>{status}</span>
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
    outline: 2px solid #8fb0ee;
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
    font-size: 0.85em;
  }
  nav button.on {
    border-color: #4f7fd6;
    background: var(--message-blue);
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
    font-size: 0.85em;
    white-space: nowrap;
  }
  .tag {
    justify-self: start;
    padding: 0 0.4em;
    border-radius: var(--corner);
    background: var(--panel-raised);
    border: 1px solid var(--hairline);
    font-size: 0.75em;
    font-weight: 700;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .tag.stop,
  .tag.penalty {
    border-color: var(--flag-red);
    background: var(--flag-red);
    color: #fff;
  }
  .tag.flag,
  .tag.safetyCar {
    border-color: var(--flag-yellow);
    background: var(--flag-yellow);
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
    font-size: 0.8em;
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
    font-size: 0.85em;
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
