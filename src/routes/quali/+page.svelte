<script lang="ts">
  import { driverName, driverRow } from "../../lib/driverName";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { buildBoard, lapNow, lapTime, marginTone, runningTime, signed, type Row } from "../../lib/quali";
  import { onMount } from "svelte";
  import { formatRemaining } from "../../lib/sectors";
  import { settings } from "../../lib/settings.svelte";
  import { waitingKey } from "../../lib/windowData";
  import { minSize } from "../../lib/windows";

  const MIN = minSize("quali");

  const connected = $derived(live.connection?.kind === "connected");
  // In practice the core sends the cars for the Potential window only.
  const quali = $derived(connected && live.quali?.practice !== true ? live.quali : null);
  const board = $derived(quali && quali.part !== null ? buildBoard(quali, settings.value.qualiRows) : null);
  // No knockout (Q3, or fewer cars than places): everyone against pole.
  const pole = $derived(board !== null && !board.knockout);

  // The running lap time: the core sends it twice a second, here it runs on smoothly.
  let receivedAt = $state(performance.now());
  let tick = $state(performance.now());
  $effect(() => {
    void live.quali;
    receivedAt = performance.now();
  });
  onMount(() => {
    const timer = setInterval(() => (tick = performance.now()), 100);
    return () => clearInterval(timer);
  });

  const message = $derived.by(() => {
    const key = waitingKey(live.connection, live.field !== null);
    if (key) return i18n.t(key);
    if (!quali) return i18n.t("quali.only");
    if (!board) return i18n.t("quali.noPart");
    return board.rows.length === 0 ? i18n.t(board.firstShown === 1 ? "quali.noTimesFirst" : "quali.noTimes", { n: board.firstShown }) : "";
  });

  const title = $derived(
    board?.part === 3 ? i18n.t("quali.titlePole") : board?.part ? i18n.t("quali.title", { part: board.part }) : i18n.t("window.quali"),
  );
  const right = $derived.by(() => {
    const parts: string[] = [];
    const time = connected ? formatRemaining(live.remaining) : "";
    if (time) parts.push(i18n.t("quali.left", { time }));
    if (board?.through && board.knockout) parts.push(i18n.t("quali.through", { n: board.through }));
    return parts.join(" · ");
  });

  // The running time sits still on its decimal point: the font has no tabular
  // figures, so each part is a box as wide as the widest digits it can hold.
  const WHOLE_GHOSTS = Array.from({ length: 10 }, (_, d) => `${d}:${d}${d}`);
  const TENTH_GHOSTS = Array.from({ length: 10 }, (_, d) => String(d));

  /** "1:02.3" → ["1:02", "3"]; null when there is no running time. */
  function running(row: Row): [string, string] | null {
    const ms = lapNow(row.car.lapMs, receivedAt, tick, quali?.paused === true);
    if (ms === null) return null;
    const [whole, tenth] = runningTime(ms / 1000).split(".");
    return [whole, tenth ?? "0"];
  }

  /** The sector the driver is in now (S1 to S3), and where the lap would put them. */
  function sectorText(row: Row): string {
    const now = row.now;
    if (now.kind !== "flying") return "";
    const sector = i18n.t("quali.sector", { n: Math.min(now.done + 1, 3) });
    return row.place === null ? ` · ${sector}` : ` · ${i18n.t("quali.sectorPlace", { sector, p: row.place })}`;
  }

  function nowText(row: Row): string {
    const now = row.now;
    switch (now.kind) {
      case "pit":
        return i18n.t(now.noTime ? "quali.inPitNoTime" : "quali.inPit");
      case "outLap":
        return i18n.t("quali.outLap");
      case "stopped":
        return i18n.t("quali.stopped");
      case "slow":
        return i18n.t("quali.slow");
      case "flying":
        return i18n.t("quali.flying");
      default:
        return "";
    }
  }

  const tone = (row: Row) => (pole ? "none" : marginTone(row.margin));
</script>

{#snippet cutoff(reference: number | null)}
  <tr class="line">
    <td colspan="5">
      <span>{reference !== null ? i18n.t("quali.cutoff", { time: lapTime(reference) }) : i18n.t("quali.cutoffNoTime")}</span>
    </td>
  </tr>
{/snippet}

<Panel label="quali" name={title} min={MIN} {right} scale={[46, 24]}>
  {#if message || !board}
    <p class="empty">{message}</p>
  {:else}
    <table>
      <thead>
        <tr>
          <th class="pos">{i18n.t("quali.pos")}</th>
          <th class="driver">{i18n.t("quali.driver")}</th>
          <th>{i18n.t("quali.best")}</th>
          <th>{i18n.t(pole ? "quali.gap" : "quali.margin")}</th>
          <th class="now">{i18n.t("quali.now")}</th>
        </tr>
      </thead>
      <tbody>
        {#each board.rows as row, i (row.car.number)}
          {#if board.lineAfter === i}{@render cutoff(board.reference)}{/if}
          <tr class={{ below: board.lineAfter !== null && i >= board.lineAfter }} {...driverRow(row.car.number, row.car.colour)}>
            <td class="pos">P{row.car.position}</td>
            <td class="driver">
              <b {...driverName(row.car.number, row.car.colour)}>{row.car.name}</b>
            </td>
            <td class={{ muted: row.car.best === null }}>{row.car.best === null ? i18n.t("quali.noTime") : lapTime(row.car.best)}</td>
            <td class="margin {tone(row)}">
              {#if row.margin === null}–{:else if pole}{row.margin === 0 ? "" : signed(row.margin)}{:else}{signed(row.margin)}{/if}
            </td>
            <td class="now">
              {#if nowText(row)}
                <span class={["state", row.now.kind, { threat: row.threat }]}
                  >{nowText(row)}{#if row.now.kind === "flying"}{const time = $derived(running(row))}{#if time !== null}
                      <span class="clock whole"
                        >{#each WHOLE_GHOSTS as ghost (ghost)}<span class="ghost" aria-hidden="true">{ghost}</span>{/each}<span
                          >{time[0]}</span
                        ></span
                      >.<span class="clock tenth"
                        >{#each TENTH_GHOSTS as ghost (ghost)}<span class="ghost" aria-hidden="true">{ghost}</span>{/each}<span
                          >{time[1]}</span
                        ></span
                      >{/if}{sectorText(row)}{/if}</span
                >
              {/if}
              {#if row.atRisk}<span class="risk">{i18n.t("quali.atRisk")}</span>{/if}
            </td>
          </tr>
        {/each}
        {#if board.lineAfter === board.rows.length}{@render cutoff(board.reference)}{/if}
      </tbody>
    </table>
    <footer>{i18n.t(pole ? "quali.notePole" : "quali.note")}</footer>
  {/if}
</Panel>

<style>
  /* The running lap time in boxes as wide as the widest digits, lined up on the
     decimal point: the font has no tabular figures, so without it the time wobbles. */
  .clock {
    display: inline-grid;
  }
  .clock.whole {
    justify-items: end;
  }
  .clock.tenth {
    justify-items: start;
  }
  .clock > span {
    grid-area: 1 / 1;
  }
  .ghost {
    visibility: hidden;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }
  th {
    padding: 0.5em 0.5em 0.2em;
    color: var(--text-muted);
    font-size: var(--size-label);
    font-weight: 500;
    text-align: left;
    text-transform: uppercase;
  }
  td {
    padding: 0.4em 0.5em;
    border-top: 1px solid var(--hairline);
    white-space: nowrap;
  }
  th:first-child,
  td:first-child {
    padding-left: 0.9em;
  }
  .pos {
    width: 3em;
    color: var(--text-muted);
  }
  .driver b {
    font-family: var(--font-display);
    font-weight: 700;
  }
  .muted {
    color: var(--text-muted);
  }
  .margin {
    font-weight: 700;
  }
  .margin.safe {
    color: var(--good);
  }
  .margin.close {
    color: var(--alert-yellow);
  }
  .margin.out {
    color: var(--red-text);
  }
  .now {
    width: 40%;
  }
  .state {
    font-size: var(--size-small);
    font-weight: 700;
    color: var(--text-soft);
  }
  .state.pit,
  .state.stopped,
  .state.slow {
    color: var(--text-muted);
  }
  .state.flying {
    color: var(--text);
  }
  /* Green: this lap gets the driver through. */
  .state.threat {
    padding: 0.2em 0.5em;
    border-radius: var(--corner);
    background: var(--good);
    color: var(--ink);
  }
  /* Yellow warning: a lap below the line would push this driver out. */
  .risk {
    margin-left: 0.5em;
    padding: 0.2em 0.5em;
    border-radius: var(--corner);
    background: var(--alert-yellow);
    color: var(--ink);
    font-size: var(--size-small);
    font-weight: 700;
  }
  .line td {
    padding: 0.15em 0;
    border-top: none;
    text-align: center;
    background: linear-gradient(var(--f1-red), var(--f1-red)) center / 100% 2px no-repeat;
  }
  .line span {
    padding: 0.2em 0.7em;
    background: var(--f1-red);
    color: var(--text);
    font-size: var(--size-label);
    font-weight: 700;
    text-transform: uppercase;
  }
  footer {
    margin-top: auto;
    padding: 0.4em 0.9em;
    color: var(--text-muted);
    font-size: var(--size-label);
  }
</style>
