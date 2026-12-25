<script lang="ts">
  // What can be set for one window only.
  import { emit } from "@tauri-apps/api/event";
  import { i18n } from "../i18n/i18n.svelte";
  import { pitLossRows } from "../pitLossTable";
  import type { BattleRules } from "../race";
  import { TRIGGERS } from "../director";
  import { live } from "../live.svelte";
  import { CIRCUITS, circuitByKey } from "../radar/circuits";
  import { RANGES_KM } from "../radar/geo";
  import {
    BATTLE_LIMITS,
    CRASH_SECONDS_MAX,
    CRASH_SECONDS_MIN,
    DEFAULT_SETTINGS,
    DISPLAY_SECONDS_MAX,
    DISPLAY_SECONDS_MIN,
    JUMP_SECONDS_MAX,
    JUMP_SECONDS_MIN,
    LOSS_SHARE_MAX,
    LOSS_SHARE_MIN,
    LOSS_SHARE_STEP,
    PIT_LOSS_MAX,
    PIT_LOSS_MIN,
    PIT_LOSS_STEP,
    QUALI_ROWS_MAX,
    QUALI_ROWS_MIN,
    TURN_MAX,
    TURN_STEP,
  } from "../settings";
  import { MAP_DRIVERS, SECTOR_VIEWS } from "../sectors";
  import { settings } from "../settings.svelte";
  import { shortcutLabel } from "../shortcuts";
  import { officialTurn } from "../trackMap";
  import type { WindowName } from "../windows";
  import DriverSelect from "./DriverSelect.svelte";
  import SectorsRoom from "./SectorsRoom.svelte";
  import StepRow from "./StepRow.svelte";
  import Switch from "./Switch.svelte";
  import type { View } from "./view";

  let { name, showView }: { name: WindowName; showView: (view: View) => void } = $props();

  const RULES = Object.keys(DEFAULT_SETTINGS.battle) as (keyof BattleRules)[];
  const circuitOptions = [...CIRCUITS].sort((a, b) => a.name.localeCompare(b.name));
  const lossRows = $derived(name === "pits" ? pitLossRows(settings.value) : []);

  // The map is turned per circuit: that of the session MultiViewer shows.
  const shape = $derived(live.trackShape);
  const turned = $derived(shape ? (settings.value.sectorsTurn[shape.key] ?? 0) : 0);
  function setTurn(degrees: number) {
    if (shape) settings.update({ sectorsTurn: { ...settings.value.sectorsTurn, [shape.key]: degrees } });
  }

  function setRule(key: keyof BattleRules, value: number) {
    settings.update({ battle: { ...settings.value.battle, [key]: value } });
  }

  // Lets you see (and size) the race control window without waiting for a real message.
  function showTestMessage() {
    void emit("raceControl", {
      utc: "",
      lap: 6,
      message: "FIA STEWARDS: CAR 43 (COL) TIME 1:31.500 DELETED - TRACK LIMITS AT TURN 3 LAP 6 15:30:00",
      kind: "lapTimeDeleted",
      drivers: [{ number: "43", tla: "COL", colour: "#2293D1" }],
    });
  }
</script>

{#if name === "racecontrol"}
  <StepRow id="s-display" text={i18n.t("config.displaySeconds")} value={settings.value.raceControlDisplaySeconds} min={DISPLAY_SECONDS_MIN} max={DISPLAY_SECONDS_MAX} set={(n) => settings.update({ raceControlDisplaySeconds: n })} />
  <div class="row">
    <span id="s-lap">{i18n.t("config.showLap")}</span>
    <Switch on={settings.value.raceControlShowLap} labelledby="s-lap" onclick={() => settings.update({ raceControlShowLap: !settings.value.raceControlShowLap })} />
  </div>
  <div class="end">
    <button class="ghost" onclick={showTestMessage}>{i18n.t("config.testMessage")}</button>
  </div>
{:else if name === "sectors"}
  <div class="row">
    <span id="s-sectorsview">
      {i18n.t("config.sectorsView")}
      {#if settings.value.sectorsView === "circuit"}<small class="row-note">{i18n.t("config.sectorsView.note")}</small>{/if}
    </span>
    <div class="select">
      <select
        aria-labelledby="s-sectorsview"
        value={settings.value.sectorsView}
        onchange={(e) => settings.update({ sectorsView: SECTOR_VIEWS.find((v) => v === e.currentTarget.value) })}
      >
        {#each SECTOR_VIEWS as v (v)}
          <option value={v}>{i18n.t(`config.sectorsView.${v}`)}</option>
        {/each}
      </select>
    </div>
  </div>
  {#if settings.value.sectorsView === "circuit"}
    <SectorsRoom />
    <div class="row">
      <span id="s-sectorsdrivers">
        {i18n.t("config.sectorsDrivers")}
        {#if settings.value.sectorsDrivers !== "none"}<small class="row-note">{i18n.t(`config.sectorsDrivers.${settings.value.sectorsDrivers}.note`)}</small>{/if}
      </span>
      <div class="select">
        <select
          aria-labelledby="s-sectorsdrivers"
          value={settings.value.sectorsDrivers}
          onchange={(e) => settings.update({ sectorsDrivers: MAP_DRIVERS.find((d) => d === e.currentTarget.value) })}
        >
          {#each MAP_DRIVERS as d (d)}
            <option value={d}>{i18n.t(`config.sectorsDrivers.${d}`)}</option>
          {/each}
        </select>
      </div>
    </div>
    {#if shape}
      <StepRow id="s-sectorsturn" text={i18n.t("config.sectorsTurn", { circuit: circuitByKey(shape.key)?.name ?? "" }).trim()} value={turned} min={-TURN_MAX} max={TURN_MAX} step={TURN_STEP} set={setTurn} />
      <div class="end">
        <button class={["ghost", { active: turned === 0 }]} onclick={() => setTurn(0)}>{i18n.t("config.sectorsTurn.north")}</button>
        <button class={["ghost", { active: turned === officialTurn(shape) }]} onclick={() => setTurn(officialTurn(shape))}>{i18n.t("config.sectorsTurn.official")}</button>
      </div>
    {:else}
      <p class="row-note">{i18n.t("config.sectorsTurn.none")}</p>
    {/if}
  {/if}
{:else if name === "crash"}
  <StepRow id="s-crash" text={i18n.t("config.crashSeconds")} value={settings.value.crashDisplaySeconds} min={CRASH_SECONDS_MIN} max={CRASH_SECONDS_MAX} set={(n) => settings.update({ crashDisplaySeconds: n })} />
{:else if name === "radar"}
  <div class="row">
    <span id="s-circuit">{i18n.t("config.radarCircuit")}</span>
    <div class="select">
      <select
        aria-labelledby="s-circuit"
        value={String(settings.value.radarCircuit)}
        onchange={(e) => {
          const v = e.currentTarget.value;
          settings.update({ radarCircuit: v === "auto" ? "auto" : Number(v) });
        }}
      >
        <option value="auto">{i18n.t("config.radarAuto")}</option>
        {#each circuitOptions as c (c.key)}
          <option value={String(c.key)}>{c.name}{c.kind === "estimate" ? ` (${i18n.t("radar.estimate").toLowerCase()})` : ""}</option>
        {/each}
      </select>
    </div>
  </div>
  <div class="row">
    <span id="s-range">{i18n.t("config.radarRange")}</span>
    <div class="select">
      <select
        aria-labelledby="s-range"
        value={String(settings.value.radarRangeKm)}
        onchange={(e) => settings.update({ radarRangeKm: RANGES_KM.find((r) => String(r) === e.currentTarget.value) })}
      >
        {#each RANGES_KM as r (r)}
          <option value={String(r)}>{r} km</option>
        {/each}
      </select>
    </div>
  </div>
{:else if name === "moments"}
  <StepRow id="s-jump" text={i18n.t("config.jumpSeconds")} value={settings.value.jumpSeconds} min={JUMP_SECONDS_MIN} max={JUMP_SECONDS_MAX} step={5} set={(n) => settings.update({ jumpSeconds: n })} />
{:else if name === "missed"}
  <div class="row">
    <span id="s-away">{i18n.t("shortcuts.action.away")}</span>
    <button class="ghost" id="open-shortcuts-away" aria-describedby="s-away" onclick={() => showView("shortcuts")}>{shortcutLabel(settings.value.shortcuts.away) || i18n.t("shortcuts.off")}</button>
  </div>
{:else if name === "quali"}
  <StepRow id="s-quali" text={i18n.t("config.qualiRows")} value={settings.value.qualiRows} min={QUALI_ROWS_MIN} max={QUALI_ROWS_MAX} set={(n) => settings.update({ qualiRows: n })} />
  <div class="row">
    <span id="s-lapbars">
      {i18n.t("config.qualiLapBars")}
      <small class="row-note">{i18n.t("config.qualiLapBars.note")}</small>
    </span>
    <Switch on={settings.value.qualiLapBars} labelledby="s-lapbars" onclick={() => settings.update({ qualiLapBars: !settings.value.qualiLapBars })} />
  </div>
{:else if name === "battles"}
  <details>
    <summary>{i18n.t("config.rules")}</summary>
    {#each RULES as key (key)}
      {const limit = $derived(BATTLE_LIMITS[key])}
      <StepRow id={`s-${key}`} text={i18n.t(`rule.${key}`)} value={settings.value.battle[key]} min={limit.min} max={limit.max} step={limit.step} set={(n) => setRule(key, n)} />
    {/each}
    <div class="end">
      <button class="ghost" onclick={() => settings.update({ battle: { ...DEFAULT_SETTINGS.battle } })}>{i18n.t("config.reset")}</button>
    </div>
  </details>
{:else if name === "tyres"}
  <div class="row">
    <span id="s-tyrerule">{i18n.t("config.tyresShowRule")}</span>
    <Switch on={settings.value.tyresShowRule} labelledby="s-tyrerule" onclick={() => settings.update({ tyresShowRule: !settings.value.tyresShowRule })} />
  </div>
{:else if name === "pits"}
  <StepRow id="s-pitloss" text={i18n.t("config.pitLoss")} value={settings.value.pitLoss} min={PIT_LOSS_MIN} max={PIT_LOSS_MAX} step={PIT_LOSS_STEP} set={(n) => settings.update({ pitLoss: n })} />
  <div class="row">
    <span id="s-pittable">
      {i18n.t("pitTable.row")}
      <small class="row-note">{i18n.t("pitTable.rowSummary", { n: lossRows.length, own: lossRows.filter((r) => r.own).length, check: lossRows.filter((r) => r.normalSource === "few" || r.normalSource === "default").length })}</small>
    </span>
    <button class="ghost" id="open-pitloss" aria-describedby="s-pittable" onclick={() => showView("pitLoss")}>{i18n.t("pitTable.open")} ›</button>
  </div>
  <StepRow id="s-scshare" text={i18n.t("config.scLossShare")} value={settings.value.scLossShare} min={LOSS_SHARE_MIN} max={LOSS_SHARE_MAX} step={LOSS_SHARE_STEP} set={(n) => settings.update({ scLossShare: n })} />
  <StepRow id="s-vscshare" text={i18n.t("config.vscLossShare")} value={settings.value.vscLossShare} min={LOSS_SHARE_MIN} max={LOSS_SHARE_MAX} step={LOSS_SHARE_STEP} set={(n) => settings.update({ vscLossShare: n })} />
  <div class="row">
    <span id="s-pitdriver">{i18n.t("config.pitDriver")}</span>
    <DriverSelect value={settings.value.pitDriver} labelledby="s-pitdriver" none={i18n.t("config.pitDriverAuto")} onchange={(n) => settings.update({ pitDriver: n })} />
  </div>
{:else if name === "director"}
  <div class="row">
    <span id="s-director">
      {i18n.t("director.help.open")}
      <small class="row-note">{i18n.t("director.help.summary", { on: TRIGGERS.filter((t) => settings.value.directorTriggers[t]).length, all: TRIGGERS.length })}</small>
    </span>
    <button class="ghost" id="open-director" aria-describedby="s-director" onclick={() => showView("director")}>{i18n.t("pitTable.open")} ›</button>
  </div>
{/if}

<style>
  summary {
    padding: 14px 0;
    border-bottom: 1px solid var(--c-line);
    color: var(--c-soft);
    cursor: pointer;
  }
</style>
