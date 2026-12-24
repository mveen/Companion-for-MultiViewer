<script lang="ts">
  import { driverName, driverRow } from "../../lib/driverName";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { buildPotential, type PotentialRow } from "../../lib/potential";
  import { lapTime, signed } from "../../lib/quali";
  import { formatRemaining } from "../../lib/sectors";
  import { waitingKey } from "../../lib/windowData";
  import { minSize } from "../../lib/windows";

  const MIN = minSize("potential");

  const connected = $derived(live.connection?.kind === "connected");
  const quali = $derived(connected ? live.quali : null);
  const potential = $derived(quali ? buildPotential(quali) : null);
  const practice = $derived(quali?.practice === true);

  const message = $derived.by(() => {
    const key = waitingKey(live.connection, live.field !== null);
    if (key) return i18n.t(key);
    if (!quali || !potential) return i18n.t("potential.only");
    return potential.rows.some((r) => r.ideal !== null) ? "" : i18n.t("potential.noSectors");
  });

  const title = $derived(
    practice ? i18n.t("potential.titlePractice") : quali?.part ? i18n.t("potential.title", { part: quali.part }) : i18n.t("window.potential"),
  );
  const right = $derived.by(() => {
    const time = connected ? formatRemaining(live.remaining) : "";
    return time ? i18n.t("quali.left", { time }) : "";
  });

  /** What the car is doing, in the same words as the knockout board. */
  function nowText(row: PotentialRow): string {
    const now = row.now;
    switch (now.kind) {
      case "pit":
        return i18n.t("quali.inPit");
      case "outLap":
        return i18n.t("quali.outLap");
      case "stopped":
        return i18n.t("quali.stopped");
      case "slow":
        return i18n.t("quali.slow");
      case "flying":
        return `${i18n.t("quali.flying")} · ${i18n.t("quali.sector", { n: Math.min(now.done + 1, 3) })}`;
      default:
        return "";
    }
  }

  const holders = $derived(
    (potential?.holders ?? [])
      .map((h, i) => (h ? i18n.t("potential.holder", { n: i + 1, name: h.name }) : ""))
      .filter((text) => text !== "")
      .join(" · "),
  );
</script>

<Panel label="potential" name={title} min={MIN} {right} scale={[52, 24]}>
  {#if message || !potential}
    <p class="empty">{message}</p>
  {:else}
    <div class="fit">
      <table>
        <thead>
          <tr>
            <th class="pos">{i18n.t("potential.rank")}</th>
            <th class="driver">{i18n.t("potential.driver")}</th>
            <th>{i18n.t("potential.ideal")}</th>
            <th class="best">{i18n.t("potential.best")}</th>
            <th>{i18n.t("potential.inHand")}</th>
            <th class="sectors">{i18n.t("potential.sectors")}</th>
            <th class="now">{i18n.t("potential.now")}</th>
          </tr>
        </thead>
        <tbody>
          {#each potential.rows as row, i (row.car.number)}
            {#if row.out && !potential.rows[i - 1]?.out}
              <tr class="divider"><td colspan="7">{i18n.t("potential.knockedOut")}</td></tr>
            {/if}
            <tr class={{ out: row.out }} {...driverRow(row.car.number, row.car.colour)}>
              <td class="pos">{row.rank ?? "–"}</td>
              <td class="driver">
                <b {...driverName(row.car.number, row.out ? "" : row.car.colour)}>{row.car.name}</b>
              </td>
              <td class={["ideal", { muted: row.ideal === null }]}>{row.ideal === null ? "–" : lapTime(row.ideal)}</td>
              <td class={["best", { muted: row.best === null }]}>{row.best === null ? i18n.t("quali.noTime") : lapTime(row.best)}</td>
              <td class="hand">{row.inHand === null ? "–" : signed(-row.inHand)}</td>
              <td class="sectors">
                <span class="chips">
                  {#each row.toFastest as gap, i (i)}
                    {const own = $derived(row.car.bestSectors[i])}
                    <span
                      class={["chip", { fastest: gap === 0 && !row.out, none: gap === null }]}
                      title={own === null ? undefined : i18n.t("potential.sectorTitle", { n: i + 1, time: lapTime(own) })}
                      >{gap === null ? "–" : gap === 0 && !row.out ? i18n.t("potential.fastest") : signed(gap)}</span
                    >
                  {/each}
                </span>
              </td>
              <td class="now">
                {#if nowText(row)}<span class="state {row.now.kind}">{nowText(row)}</span>{/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <div class="theory">
      <span
        ><span class="label">{i18n.t(practice ? "potential.theoreticalBest" : "potential.theoreticalPole")}</span>
        <b>{potential.theoretical === null ? "–" : lapTime(potential.theoretical)}</b></span
      >
      <span class="muted"
        >{holders}{#if potential.fastestLap !== null}{holders ? " · " : ""}{i18n.t(practice ? "potential.fastestNow" : "potential.poleNow", {
            time: lapTime(potential.fastestLap),
          })}{/if}</span
      >
    </div>
    <footer>{i18n.t("potential.note")}</footer>
  {/if}
</Panel>

<style>
  /* A narrower window drops columns instead of cutting them off: first the best lap
     (ideal lap and in hand still give it), then the sectors. In em, so it follows the text size. */
  .fit {
    container-type: inline-size;
  }
  @container (max-width: 58em) {
    .best {
      display: none;
    }
  }
  @container (max-width: 50em) {
    .sectors {
      display: none;
    }
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }
  th {
    padding: 0.5em 0.4em 0.2em;
    color: var(--text-muted);
    font-size: var(--size-label);
    font-weight: 500;
    text-align: left;
    text-transform: uppercase;
    white-space: nowrap;
  }
  td {
    padding: 0.4em;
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
  .ideal {
    font-weight: 700;
  }
  .best {
    color: var(--text-soft);
  }
  .muted {
    color: var(--text-muted);
    font-weight: 400;
  }
  /* Soft lilac: the time still in hand, linked to the purple of the fastest sector. */
  .hand {
    color: #c9b8ff;
  }
  .chips {
    display: grid;
    grid-template-columns: repeat(3, 4.6em);
    gap: 0.25em;
  }
  .chip {
    padding: 0.15em 0;
    border-radius: var(--corner);
    background: var(--panel-raised);
    color: var(--text-soft);
    font-size: var(--size-label);
    text-align: center;
  }
  /* Purple, as F1 shows the fastest sector of the session. */
  .chip.fastest {
    background: #7b2fbf;
    color: var(--text);
    font-weight: 700;
  }
  .chip.none {
    color: var(--text-muted);
  }
  /* Knocked out in an earlier part: still listed, but all in grey. Not see-through: then it is hard to read. */
  tr.out td,
  tr.out .chip,
  tr.out .state {
    color: var(--text-muted);
    font-weight: 400;
  }
  tr.out .chip {
    background: none;
  }
  tr.divider td {
    padding: 0.5em 0.9em 0.2em;
    color: var(--text-muted);
    font-size: var(--size-label);
    font-weight: 500;
    text-transform: uppercase;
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
    padding: 0.2em 0.5em;
    border-radius: var(--corner);
    background: var(--good);
    color: var(--ink);
  }
  .theory {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: baseline;
    gap: 0.3em 1em;
    padding: 0.5em 0.9em;
    border-top: 1px solid var(--hairline);
  }
  .theory .label {
    margin-right: 0.5em;
    color: var(--text-muted);
    font-size: var(--size-label);
    text-transform: uppercase;
  }
  .theory .muted {
    font-size: var(--size-small);
  }
  footer {
    margin-top: auto;
    padding: 0.4em 0.9em;
    color: var(--text-muted);
    font-size: var(--size-label);
  }
</style>
