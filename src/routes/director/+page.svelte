<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { emit } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import {
    candidates,
    chosenShot,
    cutDone,
    decide,
    MIN_SHOT_MS,
    newMemory,
    QUIET_SHOT_MS,
    STOPPED_SHOT_MS,
    nextByHand,
    observe,
    TRIGGERS,
    type Candidate,
    type Reason,
    type Shot,
    type StoppedMessage,
    type Trigger,
  } from "../../lib/director";
  import { readSessionType } from "../../lib/configView";
  import type { DirectorScreen } from "../../lib/coreTypes";
  import { triggerText } from "../../lib/directorText";
  import { listenAll } from "../../lib/events";
  import { formatClock } from "../../lib/i18n/format";
  import { driverName } from "../../lib/driverName";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import type { MessageKey } from "../../lib/i18n/locales/en";
  import { live } from "../../lib/live.svelte";
  import Panel from "../../lib/Panel.svelte";
  import { readableColour } from "../../lib/rcm";
  import { settings } from "../../lib/settings.svelte";
  import { waitingKey } from "../../lib/windowData";
  import { minSize } from "../../lib/windows";

  const MIN = minSize("director");
  /** A driver that could not be switched to is skipped for this long. */
  const BLOCK_MS = 30_000;
  const LOG_LINES = 6;

  type LogLine = { at: number; tla: string; colour: string; reason: Reason };

  const connected = $derived(live.connection?.kind === "connected");
  const neutral = $derived(
    ["safetyCar", "red", "virtualSafetyCar", "virtualSafetyCarEnding"].includes(live.snapshot?.track ?? ""),
  );
  const videoPaused = $derived(live.sync?.state === "paused");

  // What the director remembers between looks; not reactive on purpose.
  const memory = newMemory();
  let stoppedMessages: StoppedMessage[] = [];
  const blocked = new Map<string, number>();

  let now = $state(Date.now());
  let screens = $state<DirectorScreen[] | null>(null);
  let shot = $state<Shot | null>(null);
  let colour = $state("");
  let next = $state<Candidate[]>([]);
  let held = $state(false);
  let paused = $state(false);
  let cutting = $state<string | null>(null);
  let failure = $state("");
  let log = $state<LogLine[]>([]);

  const screen = $derived(screens?.find((s) => s.director) ?? null);
  /** MultiViewer would open the new onboard on the visible desktop, so the director waits. */
  const elsewhere = $derived(screen?.onScreen === false);
  const others = $derived((screens ?? []).filter((s) => !s.director).map((s) => s.tla));

  $effect(() => {
    observe(memory, connected ? live.field : null, Date.now(), {
      id: readSessionType(live.sessionType)?.id,
      session: live.snapshot?.session,
      track: live.snapshot?.track,
      safetyCarEnding: live.snapshot?.safetyCarEnding,
      mine: settings.value.drivers.filter((n) => n !== ""),
    });
  });

  const reasonText = (r: Reason) => i18n.t(r.key as MessageKey, r.params);

  async function cut(c: Candidate) {
    cutting = c.tla;
    failure = "";
    try {
      await invoke("director_cut", { tla: c.tla });
      shot = cutDone(memory, c, Date.now());
      colour = c.colour;
      log = [{ at: Date.now(), tla: c.tla, colour: c.colour, reason: c.reason }, ...log].slice(0, LOG_LINES);
    } catch (e) {
      const reason = String(e);
      // Not the driver's fault: try again as soon as you are back on that desktop.
      if (reason === "otherDesktop") return;
      const known = ["notOpened", "notPlaying", "notSynced", "notClosed", "noContent", "noOnboard", "shown"].includes(reason);
      failure = i18n.t("director.failed", {
        tla: c.tla,
        reason: known ? i18n.t(`director.reason.${reason}` as MessageKey) : reason,
      });
      blocked.set(c.tla, Date.now() + BLOCK_MS);
    } finally {
      cutting = null;
      await refreshScreens();
    }
  }

  async function refreshScreens() {
    try {
      screens = await invoke<DirectorScreen[]>("director_screens");
    } catch {
      screens = null;
    }
  }

  function skip(): string[] {
    const t = Date.now();
    for (const [tla, until] of blocked) if (until <= t) blocked.delete(tla);
    return [...others, ...blocked.keys()];
  }

  function look() {
    now = Date.now();
    if (!connected) return;
    const list = candidates(memory, {
      now,
      field: live.field,
      neutral,
      crashes: live.crashes,
      stoppedMessages,
      quali: live.quali,
      battle: settings.value.battle,
      triggers: settings.value.directorTriggers,
      mine: settings.value.drivers.filter((n) => n !== ""),
    });
    const decision = decide(list, shot, skip(), now, held || paused || videoPaused || elsewhere);
    next = decision.next;
    if (decision.cut && !cutting && screen) void cut(decision.cut);
  }

  function nextNow() {
    const list = [...next];
    const c = nextByHand(list, shot, skip());
    if (c && !cutting && !elsewhere) void cut(c);
  }

  const canNext = $derived(!cutting && !elsewhere && next.length > 0);
  // The phone shows this and has the same two buttons (src-tauri/src/phone_task.rs).
  $effect(() => {
    void emit("director-state", { tla: shot?.tla ?? "", colour, reason: $state.snapshot(shot?.reason) ?? null, held, canNext });
  });
  function remote(what: unknown) {
    const w = (what ?? {}) as { hold?: unknown; next?: unknown };
    if (typeof w.hold === "boolean") held = w.hold;
    if (w.next === true) nextNow();
  }

  function toggle(t: Trigger) {
    settings.update({ directorTriggers: { ...settings.value.directorTriggers, [t]: !settings.value.directorTriggers[t] } });
  }

  async function choose(id: string) {
    await invoke("director_choose", { id });
    await refreshScreens();
    const tla = screen?.tla ?? "";
    if (tla === shot?.tla) return;
    shot = chosenShot(tla, Date.now());
    colour = live.field?.cars.find((c) => c.tla === tla)?.colour ?? "";
  }

  onMount(() => {
    const stopMessages = live.onRaceControl((m) => {
      if (m.kind !== "carStopped") return;
      for (const d of m.drivers) stoppedMessages = [...stoppedMessages.slice(-9), { number: d.number, tla: d.tla, colour: d.colour, at: Date.now() }];
    });
    const stopRemote = listenAll({ "director-remote": remote });
    void refreshScreens();
    const ticker = setInterval(look, 1000);
    const poller = setInterval(() => void refreshScreens(), 2000);
    return () => {
      stopMessages();
      stopRemote();
      clearInterval(ticker);
      clearInterval(poller);
    };
  });

  const lapText = $derived(
    live.field?.race && live.field.lap !== null && live.field.totalLaps !== null
      ? i18n.t("driver.lap", { lap: live.field.lap, total: live.field.totalLaps })
      : "",
  );
  const waiting = $derived(waitingKey(live.connection, true));
  const length = $derived(shot?.trigger === "stopped" ? STOPPED_SHOT_MS : shot?.trigger === "quiet" ? QUIET_SHOT_MS : MIN_SHOT_MS);
  const left = $derived(shot ? Math.max(0, Math.ceil((length - (now - shot.since)) / 1000)) : 0);
  const progress = $derived(shot ? Math.min(1, (now - shot.since) / length) : 0);
  const status = $derived(
    cutting
      ? i18n.t("director.switching", { tla: cutting })
      : paused
        ? i18n.t("director.paused")
        : held
          ? i18n.t("director.held")
          : videoPaused
            ? i18n.t("director.videoPaused")
            : elsewhere
              ? i18n.t("director.elsewhere")
              : shot && left > 0
                ? i18n.t("director.stays", { s: length / 1000, left })
                : "",
  );
  const triggerLabel = (t: Trigger) => triggerText(t, settings.value.battle.nowGap);
  const clock = (at: number) => formatClock(at, i18n.locale, { seconds: true });
  const tint = (c: string) => (c ? readableColour(c) : "inherit");
</script>

<Panel label="director" name={i18n.t("window.director")} min={MIN} right={lapText} interactive scale={[30, 40]}>
  <div class="director" data-no-unlock>
    {#if waiting}
      <p class="empty">{i18n.t(waiting)}</p>
    {:else if screens !== null && !screen}
      <p class="empty">{i18n.t("director.noOnboard")}</p>
    {:else}
      <section>
        <div class="label">
          {i18n.t("director.screen")}
          {#if (screens?.length ?? 0) > 1}
            <select aria-label={i18n.t("director.screen")} value={screen?.id ?? ""} onchange={(e) => void choose(e.currentTarget.value)}>
              {#each screens ?? [] as s (s.id)}
                <option value={s.id}>{s.tla || s.id}</option>
              {/each}
            </select>
          {/if}
        </div>
        {#if shot}
          <div class="onair">
            <span class="tag">{i18n.t("director.onAir")}</span>
            <span class="tla" style="color: {tint(colour)}">{shot.tla}</span>
            <span class="why">{reasonText(shot.reason)}</span>
          </div>
          <div class="bar" aria-hidden="true"><i style="width: {progress * 100}%"></i></div>
        {:else}
          <p class="muted">{i18n.t("director.waiting")}</p>
        {/if}
        {#if status}<p class="small">{status}</p>{/if}
        {#if failure}<p class="small failure" role="alert">{failure}</p>{/if}
      </section>

      <section>
        <div class="label">{i18n.t("director.upNext")}</div>
        {#if next.length === 0}
          <p class="muted">{i18n.t("director.nothingNext")}</p>
        {:else}
          {#each next as c (c.number)}
            <div class="row">
              <b {...driverName(c.number, c.colour)}>{c.tla}</b>
              <span>{reasonText(c.reason)}</span>
            </div>
          {/each}
        {/if}
      </section>

      <section class="buttons">
        <button class={{ on: held }} onclick={() => (held = !held)}>{held ? i18n.t("director.release") : i18n.t("director.hold")}</button>
        <button onclick={nextNow} disabled={!canNext}>{i18n.t("director.next")}</button>
        <button class={{ on: paused }} onclick={() => (paused = !paused)}>{paused ? i18n.t("director.resume") : i18n.t("director.pause")}</button>
      </section>

      <section>
        <div class="label">{i18n.t("director.switchFor")}</div>
        {#each TRIGGERS as t (t)}
          <label class="toggle">
            <span>{triggerLabel(t)}</span>
            <input type="checkbox" role="switch" checked={settings.value.directorTriggers[t]} onchange={() => toggle(t)} />
          </label>
        {/each}
      </section>

      <section>
        <div class="label">{i18n.t("director.log")}</div>
        {#if log.length === 0}
          <p class="muted">{i18n.t("director.logEmpty")}</p>
        {:else}
          {#each log as line (line.at)}
            <div class="log">
              <span class="time">{clock(line.at)}</span>
              <b style="color: {tint(line.colour)}">{line.tla}</b>
              <span>{reasonText(line.reason)}</span>
            </div>
          {/each}
        {/if}
      </section>
    {/if}
  </div>
</Panel>

<style>
  .director {
    display: flex;
    flex-direction: column;
  }
  section {
    padding: 0.7em 0.9em;
    border-top: 1px solid var(--hairline);
  }
  section:first-child {
    border-top: 0;
  }
  .label {
    display: flex;
    align-items: center;
    gap: 0.6em;
    margin-bottom: 0.5em;
    color: var(--text-muted);
    font-size: var(--size-label);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  select {
    padding: 0.15em 0.3em;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: var(--panel-raised);
    color: var(--text);
    font: inherit;
    text-transform: none;
  }
  .onair {
    display: flex;
    align-items: baseline;
    gap: 0.6em;
    flex-wrap: wrap;
  }
  .tag {
    padding: 0.15em 0.4em;
    border-radius: var(--corner);
    background: var(--f1-red);
    font-size: var(--size-label);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .tla {
    font-family: var(--font-display);
    font-size: 1.6em;
  }
  .why {
    color: var(--text-soft);
  }
  .bar {
    height: 3px;
    margin-top: 0.6em;
    background: var(--hairline);
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--text-soft);
  }
  .small,
  .muted {
    margin: 0.4em 0 0;
    color: var(--text-muted);
    font-size: var(--size-small);
  }
  .label + .muted {
    margin-top: 0;
  }
  .failure {
    color: var(--alert-yellow);
  }
  .row,
  .log {
    display: flex;
    gap: 0.7em;
    padding: 0.35em 0;
    border-top: 1px solid var(--hairline);
  }
  .row:nth-child(2),
  .log:nth-child(2) {
    border-top: 0;
  }
  .row b,
  .log b {
    min-width: 2.6em;
    font-family: var(--font-display);
  }
  .row span {
    color: var(--text-soft);
  }
  .log {
    font-size: var(--size-small);
    color: var(--text-muted);
  }
  .log .time {
    font-variant-numeric: tabular-nums;
  }
  .buttons {
    display: flex;
    gap: 0.5em;
  }
  button {
    flex: 1;
    padding: 0.55em 0.3em;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: var(--panel-raised);
    color: var(--text);
    font: inherit;
    font-size: var(--size-small);
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  button.on {
    border-color: var(--alert-yellow);
    color: var(--alert-yellow);
  }
  .toggle {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1em;
    padding: 0.3em 0;
    color: var(--text-soft);
    font-size: var(--size-small);
    cursor: pointer;
  }
  .toggle input {
    appearance: none;
    position: relative;
    flex: none;
    width: 2.2em;
    height: 1.2em;
    margin: 0;
    border-radius: 0.6em;
    background: var(--hairline);
    cursor: pointer;
  }
  .toggle input::after {
    content: "";
    position: absolute;
    top: 0.15em;
    left: 0.15em;
    width: 0.9em;
    height: 0.9em;
    border-radius: 50%;
    background: var(--text);
    transition: left 0.15s;
  }
  .toggle input:checked {
    background: var(--flag-green);
  }
  .toggle input:checked::after {
    left: 1.15em;
  }
  .empty {
    padding: 1em 0.9em;
    color: var(--text-muted);
  }
</style>
