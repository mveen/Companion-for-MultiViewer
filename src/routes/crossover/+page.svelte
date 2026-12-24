<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount, untrack } from "svelte";
  import type { OverlayVisibility } from "../../lib/coreTypes";
  import { buildCrossover, type CrossRow, type Gamble, type Kind } from "../../lib/crossover";
  import { driverName, driverRow } from "../../lib/driverName";
  import { formatClock } from "../../lib/i18n/format";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { pitLoss } from "../../lib/pits";
  import { browserDeps } from "../../lib/radar/browser";
  import { chosenCircuit } from "../../lib/radar/circuits";
  import { viewAt } from "../../lib/radar/outlook";
  import { createOutlookFeed, type OutlookState } from "../../lib/radar/outlookFeed";
  import { settings } from "../../lib/settings.svelte";
  import Tyre from "../../lib/Tyre.svelte";
  import { waitingKey } from "../../lib/windowData";
  import { minSize } from "../../lib/windows";

  const MIN = minSize("crossover");

  const connected = $derived(live.connection?.kind === "connected");
  const field = $derived(connected ? live.field : null);
  // The same normal pit loss as the Pit stops window: own value, measured, circuit or setting.
  const loss = $derived(
    pitLoss(
      live.pits,
      settings.value.pitLoss,
      live.circuit,
      live.circuit === null ? null : (settings.value.pitLossOwn[String(live.circuit)]?.normal ?? null),
    ),
  );
  const cross = $derived(field?.race ? buildCrossover(field, live.pits?.stops ?? [], loss.seconds) : null);

  const message = $derived.by(() => {
    const key = waitingKey(live.connection, field !== null);
    if (key) return i18n.t(key);
    if (!field?.race) return i18n.t("panel.raceOnly");
    return "";
  });

  /** The type nearly everyone is on, for the "all cars on …" line. */
  const onlyKind = $derived.by((): Kind | null => {
    if (!cross || cross.pair) return null;
    const kinds = (Object.keys(cross.counts) as Kind[]).filter((k) => cross.counts[k] > 0);
    return kinds.length === 1 ? kinds[0] : null;
  });

  const lapText = $derived(
    field?.race && field.lap !== null && field.totalLaps !== null ? i18n.t("driver.lap", { lap: field.lap, total: field.totalLaps }) : "",
  );

  // Rain outlook: only while watching live, because it is today's weather, not the replay's.
  let open = $state(false);
  let outlook = $state.raw<OutlookState>({ outlook: null, fetchedAt: null, failed: false });
  let now = $state(Date.now());
  const forecast = createOutlookFeed(
    { fetchJson: browserDeps.fetchJson, schedule: browserDeps.schedule, now: () => Date.now() },
    (next) => {
      now = Date.now();
      outlook = next;
    },
  );
  const watchingLive = $derived(live.sync?.live === true);
  const circuit = $derived(chosenCircuit(settings.value.radarCircuit, live.circuit));
  $effect(() => {
    const target = open && watchingLive && cross?.pair ? circuit : null;
    untrack(() => forecast.setTarget(target));
  });
  const rainText = $derived.by(() => {
    if (!watchingLive || !outlook.outlook) return "";
    const view = viewAt(outlook.outlook, now);
    if (!view) return "";
    if (view.raining) return i18n.t("outlook.rainNow");
    if (view.rainFrom !== null) return i18n.t("outlook.rainFrom", { time: formatClock(view.rainFrom * 1000, i18n.locale) });
    return i18n.t("outlook.dry", { time: formatClock(view.until * 1000, i18n.locale) });
  });

  onMount(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    void listen<OverlayVisibility>("overlay-visibility", (e) => {
      if (e.payload.label === "crossover") open = e.payload.visible;
    }).then((fn) => {
      if (alive) unlisten = fn;
      else fn();
    });
    void invoke<Record<string, boolean>>("overlay_visibility")
      .then((v) => (open = v.crossover === true))
      .catch(() => {});
    const tick = setInterval(() => (now = Date.now()), 30_000);
    return () => {
      alive = false;
      unlisten?.();
      clearInterval(tick);
      forecast.setTarget(null);
    };
  });

  const seconds = (s: number) => s.toFixed(1);
  /** "+1.4" or "−0.6": tenths are what matters lap to lap. */
  const signedTenths = (s: number) => (Number(s.toFixed(1)) < 0 ? `−${Math.abs(s).toFixed(1)}` : `+${Math.abs(s).toFixed(1)}`);

  function verdict(): string {
    if (!cross || cross.gap === null || !cross.pair) return i18n.t("crossover.waiting");
    const faster = cross.gap < 0 ? cross.pair[1] : cross.pair[0];
    const head = i18n.t(`crossover.faster.${faster}`);
    if (cross.payback === null) return `${head} · ${i18n.t("crossover.tooClose")}`;
    if (cross.lapsLeft !== null && cross.payback > cross.lapsLeft) return `${head} · ${i18n.t("crossover.tooLate")}`;
    return `${head} · ${cross.payback === 1 ? i18n.t("crossover.paybackOne") : i18n.t("crossover.payback", { n: cross.payback })}`;
  }

  /** Which sectors both tyre types have done, e.g. "S2" or "S1 + S2". */
  const comparedSectors = $derived(
    (cross?.sectorGap ?? [])
      .map((g, i) => (g === null ? "" : `S${i + 1}`))
      .filter(Boolean)
      .join(" + "),
  );

  /** In a tyre card: green where this tyre type is faster in that sector, yellow where slower. */
  function sideTone(side: number, sector: number): string {
    const g = cross?.sectorGap[sector] ?? null;
    if (g === null) return "";
    return tone(side === 0 ? -g : g);
  }

  /** In the difference card: green where the sector agrees with the faster tyre overall, yellow where it does not. */
  function gapTone(sector: number): string {
    const g = cross?.sectorGap[sector] ?? null;
    if (g === null || !cross || cross.gap === null) return "";
    return tone(Math.sign(cross.gap) === Math.sign(g) || Math.abs(g) < 0.05 ? -Math.abs(g) : Math.abs(g));
  }

  function places(g: Gamble): string {
    if (g.gained === null) return "";
    if (g.gained === 0) return i18n.t("crossover.held");
    if (g.gained > 0) return g.gained === 1 ? i18n.t("crossover.gainedOne") : i18n.t("crossover.gained", { n: g.gained });
    return g.gained === -1 ? i18n.t("crossover.lostOne") : i18n.t("crossover.lost", { n: -g.gained });
  }

  /** "1:26.9": tenths are what this window is about. */
  function lapTenths(seconds: number): string {
    const tenths = Math.round(seconds * 10);
    const minutes = Math.floor(tenths / 600);
    const rest = ((tenths % 600) / 10).toFixed(1);
    return minutes > 0 ? `${minutes}:${rest.padStart(4, "0")}` : rest;
  }

  function rowLap(row: CrossRow): string {
    if (row.car.inPit) return i18n.t("crossover.inPit");
    if (row.lap === null) return "–";
    return `${row.estimate ? "~" : ""}${lapTenths(row.lap)}`;
  }

  /** Green = faster than the best on the other tyre, yellow = slower. */
  const tone = (vs: number | null) => (vs === null ? "" : vs <= -0.05 ? "good" : vs >= 0.05 ? "warn" : "");
</script>

{#snippet sectorRow(value: (n: number) => number | null, toneOf: (n: number) => string, who: (n: number) => string | undefined, signed = false)}
  <span class="secrow">
    {#each [0, 1, 2] as n (n)}
      {const v = $derived(value(n))}
      <span class="seccell" title={who(n)}>
        <span class="label">S{n + 1}</span>
        <b class={[v === null ? "muted" : toneOf(n), { faster: !signed && toneOf(n) === "good" }]}>{v === null ? "–" : signed ? signedTenths(v) : v.toFixed(1)}</b>
      </span>
    {/each}
  </span>
{/snippet}

<Panel label="crossover" name={i18n.t("window.crossover")} min={MIN} right={lapText} scale={[46, 24]}>
  {#if message || !cross}
    <p class="empty">{message}</p>
  {:else}
    {#if cross.pair}
      <div class="cards">
        {#each cross.best as best, i (i)}
          {const kind = $derived(cross.pair[i])}
          <div class="card">
            <span class="label">{i18n.t(`crossover.best.${kind}`)}</span>
            <b class={["big", { good: best !== null && cross.gap !== null && (i === 0 ? cross.gap > 0 : cross.gap < 0) }]}
              >{best ? lapTenths(best.time) : "–"}</b
            >
            <span class="who">
              {#if best}<Tyre compound={best.car.compound} /> <span {...driverName(best.car.number)}>{best.car.name || best.car.tla}</span>{:else}{i18n.t("crossover.noLapYet")}{/if}
            </span>
            {@render sectorRow((n) => cross.sectorBest?.[i][n]?.time ?? null, (n) => sideTone(i, n), (n) => cross.sectorBest?.[i][n]?.car.name)}
          </div>
        {/each}
        <div class="card">
          <span class="label">{i18n.t("crossover.difference")}</span>
          <b class={["big", { good: cross.payback !== null }]}>{cross.gap === null ? "–" : `${cross.gapEstimate ? "~" : ""}${seconds(Math.abs(cross.gap))} s`}</b>
          <span class="who">{verdict()}{#if cross.gapEstimate}{` · ${i18n.t("crossover.fromSectors", { list: comparedSectors })}`}{/if}</span>
          {@render sectorRow((n) => cross.sectorGap[n], (n) => gapTone(n), () => undefined, true)}
        </div>
      </div>
    {:else if onlyKind}
      <p class="calm">{i18n.t("crossover.sameTyres", { kind: i18n.t(`crossover.kind.${onlyKind}`) })}</p>
    {/if}

    {#if cross.gamble}
      {const g = $derived(cross.gamble)}
      <p class="gamble">
        <b>{i18n.t("crossover.gamble", { name: g.stop.name || g.stop.tla, lap: g.stop.lap })}</b>
        <Tyre compound={g.stop.compoundBefore} /> <span class="muted">→</span> <Tyre compound={g.stop.compoundAfter} />
        {#if places(g)}<span class={g.gained !== null && g.gained > 0 ? "good" : g.gained !== null && g.gained < 0 ? "warn" : "muted"}>· {places(g)}</span>{/if}
      </p>
    {/if}

    {#if cross.pair}
      <div class="fit">
        <table>
          <thead>
            <tr>
              <th class="pos">{i18n.t("crossover.pos")}</th>
              <th class="driver">{i18n.t("crossover.driver")}</th>
              <th>{i18n.t("crossover.tyre")}</th>
              <th class="num sec">S1</th>
              <th class="num sec">S2</th>
              <th class="num sec">S3</th>
              <th class="num last">{i18n.t("crossover.lastLap")}</th>
              <th class="num">{i18n.t("crossover.vsOther")}</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each cross.rows as row (row.car.number)}
              <tr {...driverRow(row.car.number, row.car.colour)}>
                <td class="pos">{row.car.position}</td>
                <td class="driver"><b class="name" {...driverName(row.car.number, row.car.colour)}>{row.car.name || row.car.tla || row.car.number}</b></td>
                <td>{#if row.car.compound}<Tyre compound={row.car.compound} />{/if}</td>
                {#each row.sectors as cell, i (i)}
                  <td class={["num sec", tone(cell.vs), { faster: tone(cell.vs) === "good", muted: cell.time === null }]}>
                    {cell.time !== null ? cell.time.toFixed(1) : cell.pit && !row.car.inPit ? i18n.t("crossover.pitSector") : ""}
                  </td>
                {/each}
                <td class={["num last", { muted: row.lap === null || row.car.inPit }]}>{rowLap(row)}</td>
                <td class={["num", row.difference === null ? "muted" : tone(row.difference), { estimate: row.differenceEstimate }]}>
                  {row.difference === null ? "–" : signedTenths(row.difference)}
                </td>
                <td>
                  <span class="chips">
                    {#if row.done > 0 && row.done < 3 && row.difference !== null}<span class="chip early" title={i18n.t("crossover.sectorsTitle")}
                        >{row.done === 1 ? i18n.t("crossover.sectorsOne") : i18n.t("crossover.sectors", { n: row.done })}</span
                      >{/if}
                    {#if row.box}<span class="chip box" title={row.payback === 1 ? i18n.t("crossover.boxTitleOne") : i18n.t("crossover.boxTitle", { n: row.payback ?? 0 })}>{i18n.t("crossover.box")}</span>{/if}
                    {#if row.gambledFirst}<span class="chip first">{i18n.t("crossover.gambled")}</span>{/if}
                  </span>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <footer>
        {#if rainText}<span class="rain">{rainText}</span> · {/if}{i18n.t("crossover.note", { s: seconds(loss.seconds) })}
      </footer>
    {/if}
  {/if}
</Panel>

<style>
  .cards {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 0.6em;
    padding: 0.7em 0.9em 0.3em;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 0.15em;
    min-width: 0;
    padding: 0.5em 0.7em;
    border-radius: var(--corner);
    background: var(--panel-raised);
  }
  .label {
    color: var(--text-muted);
    font-size: var(--size-label);
    text-transform: uppercase;
    white-space: nowrap;
  }
  .big {
    font-family: var(--font-display);
    font-size: 1.3em;
    font-variant-numeric: tabular-nums;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 0.35em;
    color: var(--text-soft);
    font-size: var(--size-small);
  }
  /* Three equal columns that shrink with the card instead of running out of it. */
  .secrow {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 4.2em));
    gap: 0.4em;
    margin-top: 0.35em;
    font-size: var(--size-small);
  }
  .seccell {
    display: flex;
    flex-direction: column;
  }
  .seccell b {
    font-variant-numeric: tabular-nums;
  }
  .calm {
    margin: 0;
    padding: 0.8em 0.9em 0.4em;
    color: var(--text-soft);
  }
  .gamble {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35em;
    margin: 0;
    padding: 0.5em 0.9em;
    font-size: var(--size-small);
  }
  /* In em, so it follows the text size. */
  .fit {
    container-type: inline-size;
  }
  .sec {
    font-size: var(--size-small);
  }
  /* A narrower window drops the lap first, then the sectors: the difference and the advice matter most. */
  @container (max-width: 46em) {
    .last {
      display: none;
    }
  }
  /* Then the sectors and the "gambled first" tag (the line above the table already names him). */
  @container (max-width: 38em) {
    .sec,
    .chip.first {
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
    padding: 0.35em 0.4em;
    border-top: 1px solid var(--hairline);
    white-space: nowrap;
  }
  th:first-child,
  td:first-child {
    padding-left: 0.9em;
  }
  .pos {
    width: 2.5em;
    color: var(--text-muted);
  }
  /* The name takes the room that is left and is cut off with "…" before anything else is. */
  .driver {
    width: 100%;
    max-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name {
    font-family: var(--font-display);
    font-weight: 700;
  }
  .num {
    text-align: right;
  }
  .muted {
    color: var(--text-muted);
  }
  /* Worked out from fewer than three sectors: shown, but not as firm. */
  .estimate {
    font-style: italic;
  }
  /* Green as the faster tyre, yellow as a warning: the other tyre is faster than him. */
  .good {
    color: var(--good);
  }
  .warn {
    color: var(--alert-yellow);
  }
  /* Not only green: without the colour a faster sector is still told apart. */
  .faster {
    text-decoration: underline;
    text-underline-offset: 0.2em;
  }
  .chips {
    display: flex;
    gap: 0.35em;
  }
  .chip {
    padding: 0.15em 0.5em;
    border-radius: var(--corner);
    font-size: var(--size-label);
    font-weight: 700;
    text-transform: uppercase;
  }
  /* Blue: an early, not yet firm signal. */
  .chip.early {
    background: #2c4f9e;
    color: var(--text-soft);
  }
  .chip.box {
    background: var(--alert-yellow);
    color: var(--ink);
  }
  .chip.first {
    background: var(--flag-green);
    color: var(--ink);
  }
  footer {
    margin-top: auto;
    padding: 0.4em 0.9em;
    border-top: 1px solid var(--hairline);
    color: var(--text-muted);
    font-size: var(--size-label);
    white-space: normal;
  }
  .rain {
    color: var(--text-soft);
    font-weight: 700;
  }
</style>
