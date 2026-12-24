<script lang="ts">
  import { driverName, driverRow } from "../../lib/driverName";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { defaultDuel, DUEL_MAX_GAP, rejoin, stopNotes, type Duel, type PitStop, type StopNote } from "../../lib/pits";
  import { penaltiesOf } from "../../lib/penalties";
  import PenaltyTag from "../../lib/PenaltyTag.svelte";
  import { seconds } from "../../lib/race";
  import { freeStops, neutralPhase, stopCost, type FreeStop } from "../../lib/safetyCar";
  import PitLossLine from "./PitLossLine.svelte";
  import { settings } from "../../lib/settings.svelte";
  import Tyre from "../../lib/Tyre.svelte";
  import { waitingKey } from "../../lib/windowData";
  import { minSize } from "../../lib/windows";
  import Strategy from "./Strategy.svelte";

  const MIN = minSize("pits");
  const TAB_KEY = "companion.pitsTab";
  const TABS = ["stops", "undercut", "strategy"] as const;
  type Tab = (typeof TABS)[number];

  function savedTab(): Tab {
    try {
      return TABS.find((t) => t === localStorage.getItem(TAB_KEY)) ?? "stops";
    } catch {
      return "stops";
    }
  }

  let tab = $state<Tab>(savedTab());
  // The Safety Car tab only exists while the calculator applies: it opens by itself
  // when a Safety Car or VSC starts and goes away again when it ends.
  let onSafetyCar = $state(false);
  let wasNeutral = false;
  function choose(next: Tab | "safetyCar") {
    if (next === "safetyCar") {
      onSafetyCar = true;
      return;
    }
    onSafetyCar = false;
    tab = next;
    try {
      localStorage.setItem(TAB_KEY, next);
    } catch {
      /* the choice just does not survive a restart */
    }
  }

  const connected = $derived(live.connection?.kind === "connected");
  const field = $derived(connected ? live.field : null);
  const board = $derived(live.pits);
  const neutral = $derived(
    ["safetyCar", "red", "virtualSafetyCar", "virtualSafetyCarEnding"].includes(live.snapshot?.track ?? ""),
  );
  const phase = $derived(field?.race ? neutralPhase(live.snapshot) : null);
  $effect(() => {
    const now = phase !== null;
    if (now && !wasNeutral) onSafetyCar = true;
    if (!now) onSafetyCar = false;
    wasNeutral = now;
  });
  const shownTabs = $derived(phase ? [...TABS, "safetyCar" as const] : [...TABS]);
  const current = $derived(onSafetyCar && phase ? "safetyCar" : tab);

  // ---- Stops (10A) ----
  const stops = $derived([...(board?.stops ?? [])].reverse());
  const notes = $derived(stopNotes(board?.stops ?? [], board?.duels ?? []));

  const waiting = $derived.by(() => {
    if (stops.length > 0) return "";
    const key = waitingKey(live.connection, !!field && field.cars.length > 0);
    return key ? i18n.t(key) : "";
  });

  function noteText(note: StopNote | undefined): string {
    switch (note?.kind) {
      case "inLane":
        return i18n.t("pits.inLane");
      case "neutralised":
        return i18n.t("pits.neutralised");
      case "penalty":
        return i18n.t("pits.penalty", { s: note.seconds });
      case "pitLaneStart":
        return i18n.t("pits.pitLaneStart");
      case "fastest":
        return i18n.t("pits.fastest");
      case "slow":
        return i18n.t("pits.slow", { s: seconds(note.seconds) });
      case "undercut":
        return i18n.t(note.worked ? "pits.undercutWorked" : "pits.undercutFailed", { tla: note.other });
      default:
        return "";
    }
  }

  const tone = (note: StopNote | undefined) =>
    note?.kind === "fastest" || (note?.kind === "undercut" && note.worked)
      ? "good"
      : note?.kind === "slow" || (note?.kind === "undercut" && !note.worked)
        ? "bad"
        : "";

  const lane = (s: PitStop) => (s.pitLane === null ? "–" : `${s.official ? "" : "~"}${seconds(s.pitLane)} s`);
  const position = (p: number | null) => (p === null ? "–" : `P${p}`);

  // ---- Undercut (10B) ----
  const duels = $derived(board?.duels ?? []);
  let picked = $state<string | null>(null);
  const index = $derived.by(() => {
    const i = picked === null ? -1 : duels.findIndex((d) => d.id === picked);
    return i >= 0 ? i : defaultDuel(duels);
  });
  const duel = $derived<Duel | null>(index >= 0 ? duels[index] : null);
  function step(by: number) {
    const next = duels[index + by];
    if (next) picked = next.id;
  }

  const name = (d: { tla: string; number: string }) => d.tla || `#${d.number}`;
  const biggest = $derived(Math.max(2, ...(duel?.laps ?? []).map((l) => Math.abs(l.gap))));

  /** The lap before the stops, the stop laps and the last laps: never more than six rows. */
  function shownLaps(d: Duel) {
    const keep = new Set([(d.attacker.lap ?? 0) - 1, d.attacker.lap, d.defender.lap]);
    const recent = d.laps.slice(-3).map((l) => l.lap);
    return d.laps.filter((l) => keep.has(l.lap) || recent.includes(l.lap));
  }

  function lapNote(d: Duel, lap: number) {
    if (lap === (d.attacker.lap ?? 0) - 1) return i18n.t("pits.before");
    if (lap === d.attacker.lap) return i18n.t("pits.inPits", { tla: name(d.attacker) });
    if (lap === d.defender.lap) return i18n.t("pits.inPits", { tla: name(d.defender) });
    return "";
  }

  function statusText(d: Duel) {
    if (d.status === "waiting") return i18n.t("pits.status.waiting", { tla: name(d.defender) });
    if (d.status === "stayedOut") return i18n.t("pits.status.stayedOut", { tla: name(d.defender) });
    return i18n.t(d.status === "worked" ? "pits.status.worked" : "pits.status.failed");
  }

  const pitDriver = $derived(settings.value.pitDriver || settings.value.drivers.find(Boolean) || "");
  const cost = $derived(stopCost(board, settings.value, live.circuit, phase));
  const loss = $derived(cost.normal);
  /** What a stop costs right now: less under a Safety Car or VSC. */
  const lossNow = $derived(cost.now);
  const nowSource = $derived(
    cost.nowSource === "own"
      ? i18n.t("sc.source.own")
      : cost.nowSource === "circuit"
        ? i18n.t("sc.source.circuit", { n: cost.nowStops })
        : i18n.t("sc.source.share", { p: phase === "safetyCar" ? settings.value.scLossShare : settings.value.vscLossShare }),
  );
  const me = $derived(field?.cars.find((c) => c.number === pitDriver) ?? null);
  const penalty = $derived(penaltiesOf(board).get(pitDriver) ?? 0);
  const projection = $derived(rejoin(field, board, pitDriver, lossNow + penalty));

  // ---- Safety Car ----
  const scRows = $derived(phase ? freeStops(field, board, lossNow) : []);
  /** Who would get past: at most three names, so the row stays one line. */
  const passers = (r: FreeStop) =>
    r.passedBy.length > 3 ? `${r.passedBy.slice(0, 3).map(name).join(", ")} …` : r.passedBy.map(name).join(", ");
  function verdictText(r: FreeStop) {
    switch (r.verdict) {
      case "free":
        return i18n.t("sc.free");
      case "tight":
        return i18n.t("sc.tight");
      case "costs":
        return i18n.t("sc.costs", { n: r.passedBy.length });
      case "inPit":
        return i18n.t("sc.inPit");
      default:
        return i18n.t("sc.unknown");
    }
  }
  const projectionNote = $derived.by(() => {
    if (!pitDriver) return i18n.t("pits.chooseDriver");
    const key = waitingKey(live.connection, !!field && field.cars.length > 0);
    if (key) return i18n.t(key);
    if (!field?.race) return i18n.t("panel.raceOnly");
    if (!me) return i18n.t("driver.absent", { n: pitDriver });
    if (me.inPit) return i18n.t("pits.inPitNow");
    if (me.out) return i18n.t("driver.out");
    return projection ? "" : i18n.t("pits.noGap");
  });

  const strategyWaiting = $derived.by(() => {
    const key = waitingKey(live.connection, !!field && field.cars.length > 0);
    return key ? i18n.t(key) : "";
  });
  /** What a stop would cost under a VSC, for "possible under a VSC"; null while one is out already. */
  const vscLoss = $derived(phase ? null : stopCost(board, settings.value, live.circuit, "virtualSafetyCar").now);

  const lapText = $derived(
    field?.race && field.lap !== null && field.totalLaps !== null
      ? i18n.t("driver.lap", { lap: field.lap, total: field.totalLaps })
      : "",
  );
</script>

<Panel label="pits" name={i18n.t("window.pits")} min={MIN} right={lapText} scale={[46, 20]} interactive>
  <nav data-no-unlock>
    {#each shownTabs as t (t)}
      <button class={{ on: current === t, sc: t === "safetyCar" }} aria-pressed={current === t} onclick={() => choose(t)}>{i18n.t(`pits.tab.${t}`)}</button>
    {/each}
  </nav>

  {#if current === "safetyCar" && phase}
    <div class="scbar">
      <b>{i18n.t(`sc.bar.${phase}`, { s: seconds(lossNow) })}</b>
      <span>{nowSource} · {i18n.t("sc.normally", { s: seconds(loss.seconds) })}</span>
    </div>
    <div class="scroll" data-no-unlock>
      <table>
        <thead>
          <tr>
            <th>{i18n.t("sc.pos")}</th>
            <th>{i18n.t("pits.driver")}</th>
            <th>{i18n.t("pits.tyres")}</th>
            <th>{i18n.t("sc.rejoins")}</th>
            <th>{i18n.t("sc.behindAfter")}</th>
            <th class="wide">{i18n.t("sc.verdict")}</th>
          </tr>
        </thead>
        <tbody>
          {#each scRows as r (r.number)}
            <tr class={{ mine: settings.value.drivers.includes(r.number) }} {...driverRow(r.number, r.colour)}>
              <td>P{r.position}</td>
              <td><b class="name" {...driverName(r.number, r.colour)}>{name(r)}</b><PenaltyTag seconds={r.penalty} /></td>
              <td>
                <span class="tyres">
                  {#if r.compound}<Tyre compound={r.compound} />{/if}
                  {#if r.tyreAge !== null}<span class="muted">{r.tyreAge === 1 ? i18n.t("sc.lapOne") : i18n.t("sc.laps", { n: r.tyreAge })}</span>{/if}
                </span>
              </td>
              <td><b>{r.rejoin === null ? "–" : `P${r.rejoin}`}</b></td>
              <td>
                {#if r.behind}<b {...driverName(r.behind.number, r.behind.colour)}>{name(r.behind)}</b> <span class="muted">+{seconds(r.behind.margin)} s</span>{:else}<span class="muted">–</span>{/if}
              </td>
              <td class="wide">
                <span class="scv {r.verdict}">{verdictText(r)}</span>
                {#if r.verdict === "costs"}<span class="muted passers">{passers(r)}</span>{/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <footer>
      <PitLossLine {cost} circuit={live.circuit} measuredStops={board?.loss.stops ?? 0} />
      {i18n.t(`sc.note.${phase}`)}
    </footer>
  {:else if current === "stops"}
    {#if stops.length === 0}
      <p class="empty">{waiting || i18n.t("pits.none")}</p>
    {:else}
      <div class="scroll" data-no-unlock>
        <table>
          <thead>
            <tr>
              <th>{i18n.t("pits.lap")}</th>
              <th>{i18n.t("pits.driver")}</th>
              <th>{i18n.t("pits.lane")}</th>
              <th>{i18n.t("pits.tyres")}</th>
              <th>{i18n.t("pits.position")}</th>
              <th class="wide">{i18n.t("pits.result")}</th>
            </tr>
          </thead>
          <tbody>
            {#each stops as s, i (s.id)}
              {const note = $derived(notes.get(s.id))}
              <tr class={{ newest: i === 0 }} {...driverRow(s.number, s.colour)}>
                <td class="muted">{s.lap}</td>
                <td><b class="name" {...driverName(s.number, s.colour)}>{s.name || s.tla || s.number}</b></td>
                <td class="lane {note?.kind === 'fastest' ? 'good' : note?.kind === 'slow' ? 'bad' : ''}">
                  {lane(s)}
                  {#if s.stationary !== null}<small>{i18n.t("pits.stationary", { s: seconds(s.stationary) })}</small>{/if}
                </td>
                <td>
                  <span class="tyres">
                    <Tyre compound={s.compoundBefore} />
                    <span class="muted">→</span>
                    {#if s.compoundAfter}<Tyre compound={s.compoundAfter} />{:else}<span class="muted">…</span>{/if}
                  </span>
                </td>
                <td class="pos">
                  {position(s.positionBefore)} → {#if s.stage === "done"}{position(s.positionAfter)}{:else}<span class="muted">{i18n.t("pits.outLap")}</span>{/if}
                </td>
                <td class="wide {tone(note)}">{noteText(note)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
    <footer>{i18n.t("pits.note")}</footer>
  {:else if current === "strategy"}
    <Strategy
      {field}
      {board}
      loss={lossNow}
      {vscLoss}
      {cost}
      circuit={live.circuit}
      defaultDriver={pitDriver}
      {neutral}
      waiting={strategyWaiting}
    />
  {:else}
    <div class="undercut">
      <section class="duel">
        {#if !duel}
          <p class="empty">{i18n.t("pits.noDuels", { s: seconds(DUEL_MAX_GAP) })}</p>
        {:else}
          <div class="duelHead" data-no-unlock>
            <button aria-label={i18n.t("pits.previous")} disabled={index <= 0} onclick={() => step(-1)}>‹</button>
            <span>{i18n.t("pits.vs", { a: name(duel.attacker), b: name(duel.defender) })}</span>
            <button aria-label={i18n.t("pits.next")} disabled={index >= duels.length - 1} onclick={() => step(1)}>›</button>
          </div>
          <div class="pair">
            {#each [duel.attacker, duel.defender] as d, i (d.number)}
              <div class={{ right: i === 1 }}>
                <b class="name" {...driverName(d.number, d.colour)}>{d.name || name(d)}</b>
                <small>
                  {d.lap === null ? i18n.t("pits.notPitted") : i18n.t("pits.pitted", { lap: d.lap })}
                  {#if d.compound}· <Tyre compound={d.compound} />{/if}
                </small>
              </div>
            {/each}
          </div>
          <div class="laps">
            <small class="muted">{i18n.t("pits.gapTitle", { tla: name(duel.attacker) })}</small>
            {#each shownLaps(duel) as l (l.lap)}
              <div class="lapRow">
                <span class="muted">{i18n.t("pits.lapShort", { lap: l.lap })}</span>
                <span class={["bar", { ahead: l.gap > 0 }]} style="width: {Math.max(0.3, (Math.abs(l.gap) / biggest) * 7)}em"></span>
                <b>{l.gap > 0 ? "+" : l.gap < 0 ? "−" : ""}{seconds(Math.abs(l.gap))} s</b>
                <span class="muted">{lapNote(duel, l.lap)}</span>
              </div>
            {/each}
          </div>
          <div class="verdict">
            <span class="badge {duel.status}">{statusText(duel)}</span>
            {#if duel.gain !== null}
              <span>{i18n.t(duel.gain >= 0 ? "pits.gained" : "pits.lost", { tla: name(duel.attacker), s: seconds(Math.abs(duel.gain)) })}</span>
            {/if}
          </div>
        {/if}
      </section>

      <section class="now">
        <h2>{i18n.t("pits.ifNow")}</h2>
        {#if projectionNote}
          <p class="empty">{projectionNote}</p>
        {:else if projection && me}
          <b class="name big" {...driverName(me.number, me.colour)}>{me.tla || me.number}</b>
          <div class="rejoin"><span class="muted">{i18n.t("pits.rejoins")}</span> <b>P{projection.position}</b></div>
          <div>
            {#if projection.ahead}
              <b {...driverName(projection.ahead.number, projection.ahead.colour)}>{projection.ahead.tla}</b>
              {i18n.t("pits.carAhead", { s: seconds(projection.ahead.margin) })}
            {:else}
              <span class="muted">{i18n.t("pits.nobodyAhead")}</span>
            {/if}
          </div>
          <div>
            {#if projection.behind}
              <b {...driverName(projection.behind.number, projection.behind.colour)}>{projection.behind.tla}</b>
              {i18n.t("pits.carBehind", { s: seconds(projection.behind.margin) })}
            {:else}
              <span class="muted">{i18n.t("pits.nobodyBehind")}</span>
            {/if}
          </div>
          {#if penalty}<small class="warn">{i18n.t("penalty.included", { s: penalty })}</small>{/if}
          {#if neutral}<small class="warn">{i18n.t("pits.neutralNow")}</small>{/if}
        {/if}
        <PitLossLine {cost} circuit={live.circuit} measuredStops={board?.loss.stops ?? 0} />
      </section>
    </div>
  {/if}
</Panel>

<style>
  button {
    font: inherit;
    color: inherit;
    cursor: pointer;
  }
  button:disabled {
    cursor: default;
    opacity: 0.4;
  }
  button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
  }
  nav {
    flex: none;
    display: flex;
    gap: 0.4em;
    padding: 0.5em 0.8em;
    cursor: default;
  }
  nav button,
  .duelHead button {
    padding: 0.3em 0.7em;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: transparent;
    font-size: var(--size-small);
  }
  .duelHead button {
    padding: 0.1em 0.6em;
    font-size: 1.3em;
    line-height: 1;
  }
  nav button.on {
    border-color: var(--control-on);
    background: var(--message-blue);
  }
  nav button.sc:not(.on) {
    border-color: var(--alert-yellow);
  }
  .scbar {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0 1em;
    padding: 0.35em 0.9em;
    background: var(--alert-yellow);
    color: var(--ink);
    font-size: var(--size-small);
  }
  tr.mine td {
    background: var(--panel-raised);
  }
  tr.mine td:first-child {
    box-shadow: inset 3px 0 0 var(--alert-yellow);
  }
  .scv {
    display: inline-block;
    padding: 0.1em 0.5em;
    border-radius: var(--corner);
    font-weight: 700;
    font-size: var(--size-small);
  }
  .scv.free {
    background: var(--good-bg);
    color: var(--good-soft);
  }
  .scv.tight {
    background: var(--doubt-bg);
    color: var(--doubt-soft);
  }
  .scv.costs {
    background: var(--bad-bg);
    color: var(--bad-soft);
  }
  .scv.inPit,
  .scv.unknown {
    color: var(--text-muted);
    font-weight: 400;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    cursor: default;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }
  th {
    position: sticky;
    top: 0;
    padding: 0.4em 0.5em 0.2em;
    background: var(--panel);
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
  tr.newest td {
    background: var(--panel-raised);
  }
  tr.newest td:first-child {
    box-shadow: inset 3px 0 0 var(--alert-yellow);
  }
  .wide {
    width: 40%;
    white-space: normal;
  }
  .name {
    font-family: var(--font-display);
    font-weight: 700;
  }
  .lane {
    font-weight: 700;
  }
  .lane small {
    display: block;
    font-weight: 400;
    color: var(--text-muted);
  }
  .passers {
    margin-left: 0.4em;
    font-size: var(--size-small);
  }
  .tyres {
    display: inline-flex;
    vertical-align: middle;
    align-items: center;
    gap: 0.3em;
  }
  .pos {
    font-weight: 700;
  }
  .muted {
    color: var(--text-muted);
    font-weight: 400;
  }
  .good {
    color: var(--good);
  }
  .bad {
    color: var(--bad);
  }
  .warn {
    color: var(--alert-yellow);
  }
  footer {
    flex: none;
    margin-top: auto;
    padding: 0.4em 0.9em;
    color: var(--text-muted);
    font-size: var(--size-label);
  }
  .undercut {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: 0.8em;
    padding: 0 0.8em 0.6em;
    overflow-y: auto;
    cursor: default;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 0.4em;
    padding: 0.6em 0.8em;
    background: var(--panel-raised);
  }
  .duel {
    flex: 3 1 18em;
  }
  .now {
    flex: 2 1 12em;
  }
  h2,
  .duelHead {
    margin: 0;
    font-size: var(--size-small);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .duelHead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.6em;
  }
  .pair {
    display: flex;
    justify-content: space-between;
    gap: 1em;
  }
  .pair div {
    display: flex;
    flex-direction: column;
    gap: 0.15em;
  }
  .pair .right {
    align-items: flex-end;
  }
  .pair small {
    display: flex;
    align-items: center;
    gap: 0.3em;
    color: var(--text-muted);
  }
  .laps {
    display: flex;
    flex-direction: column;
    gap: 0.25em;
    padding-top: 0.4em;
    border-top: 1px solid var(--hairline);
  }
  .lapRow {
    display: grid;
    grid-template-columns: 2.6em 7.3em 4.2em 1fr;
    align-items: center;
    gap: 0.5em;
    font-variant-numeric: tabular-nums;
  }
  .bar {
    height: 0.9em;
    border-radius: var(--corner);
    background: var(--flag-red);
  }
  .bar.ahead {
    background: var(--flag-green);
  }
  .verdict {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6em;
    padding-top: 0.4em;
    border-top: 1px solid var(--hairline);
  }
  .badge {
    padding: 0.25em 0.6em;
    font-weight: 700;
    text-transform: uppercase;
    background: var(--hairline);
  }
  .badge.worked {
    background: var(--good);
    color: var(--ink);
  }
  .badge.failed {
    background: var(--flag-red);
  }
  .big {
    font-size: 1.3em;
  }
  .rejoin b {
    font-size: 2em;
  }
  .now .empty {
    margin: 0.5em 0;
    text-align: left;
  }
</style>
