<script lang="ts">
  import { formatClock } from "../../lib/i18n/format";
  import { driverName, driverRow } from "../../lib/driverName";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { lapTime } from "../../lib/quali";
  import { readableColour } from "../../lib/rcm";
  import { settings } from "../../lib/settings.svelte";
  import Tyre from "../../lib/Tyre.svelte";
  import {
    axisTime,
    chartScale,
    chartSeries,
    defaultSelection,
    gapText,
    runRows,
    teams,
    toggle,
    toggleTeam,
    TYRE_FILTERS,
    wearText,
    type SessionSummary,
    type TyreFilter,
  } from "../../lib/weekend";
  import { waitingKey } from "../../lib/windowData";
  import { minSize } from "../../lib/windows";

  const MIN = minSize("longruns");
  const PAD = { left: 52, right: 44, top: 10, bottom: 22 };

  const connected = $derived(live.connection?.kind === "connected");
  const board = $derived(connected ? live.weekend : null);
  let filter = $state<TyreFilter>("all");
  const rows = $derived(runRows(board, filter));

  // Who is in the chart: chosen by clicking rows or a team; until then my drivers or the fastest three.
  let chosen = $state<string[] | null>(null);
  const selected = $derived(chosen ?? defaultSelection(rows, settings.value.drivers));
  const series = $derived(chartSeries(board, selected, filter));
  const scale = $derived(chartScale(series));
  const teamList = $derived(teams(board));

  let width = $state(0);
  let height = $state(0);
  const x = (v: number) => PAD.left + ((v - 1) / Math.max(1, (scale?.maxX ?? 2) - 1)) * Math.max(1, width - PAD.left - PAD.right);
  const y = (v: number) =>
    PAD.top + ((v - (scale?.minY ?? 0)) / Math.max(0.001, (scale?.maxY ?? 1) - (scale?.minY ?? 0))) * Math.max(1, height - PAD.top - PAD.bottom);
  /** A slow lap above the chart sits on the top edge. */
  const yClamped = (v: number) => Math.min(Math.max(y(v), PAD.top), height - PAD.bottom);
  const off = (v: number) => scale !== null && (v > scale.maxY || v < scale.minY);

  const colour = (c: string) => (c ? readableColour(c.startsWith("#") ? c : `#${c}`) : "var(--text)");
  const shortSession = (name: string) => {
    const m = /^Practice (\d)$/.exec(name);
    return m ? i18n.t("longruns.fp", { n: m[1] }) : name;
  };

  const waiting = $derived.by(() => {
    const key = waitingKey(live.connection, !!board);
    return key ? i18n.t(key) : "";
  });

  const practice = $derived((board?.sessions ?? []).filter((s) => s.kind === "practice"));

  function sessionNote(s: SessionSummary): string {
    const name = shortSession(s.name);
    switch (s.state) {
      case "live":
        return i18n.t("longruns.state.live", { name });
      case "archive":
        return i18n.t("longruns.state.archive", { name, n: s.runs });
      case "waiting":
        return s.readyMs !== null
          ? i18n.t("longruns.state.waitingAt", { name, time: formatClock(s.readyMs, i18n.locale) })
          : i18n.t("longruns.state.waiting", { name });
      case "missing":
        return i18n.t("longruns.state.missing", { name });
    }
  }
  const sessionLine = $derived(practice.map(sessionNote).join(" · "));

  const nameOf = (number: string) => board?.drivers.find((d) => d.number === number);

  function pick(number: string) {
    chosen = toggle(selected, number);
  }
  function pickTeam(numbers: string[]) {
    chosen = toggleTeam(selected, numbers);
  }
</script>

<Panel label="longruns" name={i18n.t("window.longruns")} min={MIN} scale={[50, 30]} interactive>
  {#if waiting}
    <p class="empty">{waiting}</p>
  {:else}
    <nav data-no-unlock>
      {#each TYRE_FILTERS as f (f)}
        <button class={{ on: filter === f }} aria-pressed={filter === f} onclick={() => (filter = f)}>
          {#if f !== "all"}<Tyre compound={f} />{/if}{i18n.t(`longruns.filter.${f}`)}
        </button>
      {/each}
      {#if teamList.length > 0}<span class="sep"></span>{/if}
      {#each teamList as t (t.team)}
        <button class={["team", { on: t.numbers.every((n) => selected.includes(n)) }]} aria-pressed={t.numbers.every((n) => selected.includes(n))} style="--team: {colour(t.colour)}" onclick={() => pickTeam(t.numbers)} title={i18n.t("longruns.teamTitle")}>{t.team}</button>
      {/each}
    </nav>

    {#if board && board.running.length > 0}
      <p class="running" data-no-unlock>
        <b>{i18n.t("longruns.runningNow")}</b>
        {#each board.running as r (r.number)}
          {const d = $derived(nameOf(r.number))}
          <span class="run">
            <b {...driverName(r.number, d?.colour)}>{d?.tla || r.number}</b>
            <Tyre compound={r.compound} />
            {i18n.t("longruns.runningLaps", { n: r.laps })} · {lapTime(r.average)}
          </span>
        {/each}
      </p>
    {/if}

    {#if rows.length === 0}
      <p class="empty">{i18n.t(filter === "all" ? "longruns.none" : "longruns.noneOnTyre")}</p>
      {#if sessionLine}<p class="sessions">{sessionLine}</p>{/if}
    {:else}
      <div class="chart" bind:clientWidth={width} bind:clientHeight={height}>
        {#if scale && width > 0 && height > 0}
          <svg {width} {height} role="img" aria-label={i18n.t("longruns.chartLabel")}>
            {#each scale.ticksY as t (t)}
              <line class="grid" x1={PAD.left} x2={width - PAD.right} y1={y(t)} y2={y(t)} />
              <text class="axis" x={PAD.left - 6} y={y(t) + 4} text-anchor="end">{axisTime(t)}</text>
            {/each}
            {#each [1, Math.round((scale.maxX + 1) / 2), scale.maxX] as t, i (i)}
              <text class="axis" x={x(t)} y={height - 6} text-anchor={i === 0 ? "start" : i === 2 ? "end" : "middle"}
                >{i === 0 ? i18n.t("longruns.lapOne") : t}</text
              >
            {/each}
            {#each series as s (s.number)}
              {const c = $derived(colour(s.colour))}
              {const counted = $derived(s.points.filter((p) => p.counted))}
              <polyline points={counted.map((p) => `${x(p.x)},${y(p.y)}`).join(" ")} class={{ dashed: s.dashed }} style="stroke: {c}" />
              {#each s.points as p (p.lap)}
                <circle cx={x(p.x)} cy={yClamped(p.y)} r={p.counted ? 2.5 : 3.5} class={{ skip: !p.counted }} style="--c: {c}">
                  <title>{s.tla} · {i18n.t("longruns.lapTitle", { n: p.lap })}: {lapTime(p.time)}{p.counted ? "" : ` (${i18n.t("longruns.notCounted")})`}</title>
                </circle>
                {#if !p.counted && off(p.y)}<text class="up" x={x(p.x) + 6} y={yClamped(p.y) + 4} style="fill: {c}">{p.y > (scale?.maxY ?? 0) ? "↓" : "↑"}</text>{/if}
              {/each}
              {#if counted.length > 0}
                {const last = $derived(counted[counted.length - 1])}
                <text class="label" x={x(last.x) + 6} y={y(last.y) + 4} style="fill: {c}">{s.tla}</text>
              {/if}
            {/each}
          </svg>
        {/if}
      </div>

      <div class="scroll" data-no-unlock>
        <table>
          <thead>
            <tr>
              <th class="n">#</th>
              <th>{i18n.t("longruns.driver")}</th>
              <th>{i18n.t("longruns.tyre")}</th>
              <th class="n">{i18n.t("longruns.laps")}</th>
              <th class="session">{i18n.t("longruns.session")}</th>
              <th class="n">{i18n.t("longruns.average")}</th>
              <th class="n">{i18n.t("longruns.wear")}</th>
              <th class="n">{i18n.t("longruns.gap")}</th>
            </tr>
          </thead>
          <tbody>
            {#each rows as r, i (r.driver.number)}
              {const on = $derived(selected.includes(r.driver.number))}
              <tr class={{ on }} {...driverRow(r.driver.number, r.driver.colour)} onclick={() => pick(r.driver.number)} style="--team: {colour(r.driver.colour)}" title={i18n.t(on ? "longruns.rowRemove" : "longruns.rowAdd")}>
                <td class="n muted">{i + 1}</td>
                <td><button class="pick name" aria-pressed={on} style="color: {live.clicked === r.driver.number ? 'var(--text)' : colour(r.driver.colour)}">{r.driver.tla || r.driver.number}</button></td>
                <td>
                  <span class="tyre"><Tyre compound={r.run.compound} />{#if r.run.new === false}<small class="muted">{i18n.t("longruns.used")}</small>{/if}</span>
                </td>
                <td class="n">{r.run.count}</td>
                <td class="muted session">{shortSession(r.run.session)}</td>
                <td class="n"><b>{lapTime(r.run.average)}</b></td>
                <td class="n">{wearText(r.run.wear)}</td>
                <td class="n muted">{gapText(r.gap)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <footer title={i18n.t("longruns.note", { s: (board?.fuelPerLap ?? 0).toFixed(2) })}>
        {i18n.t("longruns.noteShort", { s: (board?.fuelPerLap ?? 0).toFixed(2) })}
        {#if sessionLine}<br />{sessionLine}{/if}
      </footer>
    {/if}
  {/if}
</Panel>

<style>
  button {
    font: inherit;
    color: inherit;
    cursor: pointer;
  }
  button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
  }
  nav {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4em;
    padding: 0.5em 0.8em 0.3em;
    cursor: default;
  }
  nav button {
    display: inline-flex;
    align-items: center;
    gap: 0.4em;
    padding: 0.25em 0.6em;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: transparent;
    font-size: var(--size-small);
  }
  nav button.on {
    border-color: var(--control-on);
    background: var(--message-blue);
  }
  nav button.team {
    box-shadow: inset 3px 0 0 var(--team);
  }
  .sep {
    width: 1px;
    height: 1.3em;
    margin: 0 0.3em;
    background: var(--hairline);
  }
  .running {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.2em 1em;
    margin: 0.2em 0.8em;
    padding: 0.3em 0.6em;
    border-left: 3px solid var(--flag-green);
    background: var(--panel-raised);
    font-size: var(--size-small);
    font-variant-numeric: tabular-nums;
  }
  .running > b {
    color: var(--text-muted);
    font-weight: 500;
    text-transform: uppercase;
  }
  .run {
    display: inline-flex;
    align-items: center;
    gap: 0.35em;
  }
  .chart {
    flex: 1 1 40%;
    min-height: 5em;
    margin: 0 0.4em;
  }
  svg {
    display: block;
    overflow: visible;
  }
  .grid {
    stroke: var(--hairline);
  }
  .axis {
    fill: var(--text-muted);
    font-size: var(--size-label);
    font-variant-numeric: tabular-nums;
  }
  polyline.dashed {
    stroke-dasharray: 6 4;
  }
  polyline {
    fill: none;
    stroke-width: 2.2;
    stroke-linejoin: round;
  }
  circle {
    fill: var(--c);
  }
  circle.skip {
    fill: var(--panel);
    stroke: var(--c);
    stroke-width: 1.5;
    opacity: 0.8;
  }
  .up {
    font-size: var(--size-label);
  }
  .label {
    font-size: var(--size-label);
    font-weight: 700;
  }
  .scroll {
    flex: 1 1 55%;
    min-height: 4em;
    overflow: auto;
    cursor: default;
    container-type: inline-size;
  }
  /* A narrower window drops the session first; it is also in the line at the bottom. */
  @container (max-width: 38em) {
    .session {
      display: none;
    }
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }
  th {
    position: sticky;
    top: 0;
    padding: 0.4em 0.4em 0.2em;
    background: var(--panel);
    color: var(--text-muted);
    font-size: var(--size-label);
    font-weight: 500;
    text-align: left;
    text-transform: uppercase;
    white-space: nowrap;
  }
  td {
    padding: 0.28em 0.4em;
    border-top: 1px solid var(--hairline);
    white-space: nowrap;
    vertical-align: middle;
  }
  th:first-child,
  td:first-child {
    padding-left: 0.9em;
  }
  .n {
    text-align: right;
  }
  tr {
    cursor: pointer;
  }
  tr.on td {
    background: var(--panel-raised);
  }
  tr.on td:first-child {
    box-shadow: inset 3px 0 0 var(--team);
  }
  /* Looks like the name it is; the click itself is handled by the row. */
  .pick {
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
  }
  .name {
    font-family: var(--font-display);
    font-weight: 700;
  }
  .tyre {
    display: inline-flex;
    align-items: center;
    gap: 0.4em;
  }
  .muted {
    color: var(--text-muted);
    font-weight: 400;
  }
  .sessions {
    padding: 0 0.9em;
    color: var(--text-muted);
    font-size: var(--size-label);
  }
  footer {
    flex: none;
    padding: 0.4em 0.9em;
    color: var(--text-muted);
    font-size: var(--size-label);
    white-space: normal;
  }
</style>
