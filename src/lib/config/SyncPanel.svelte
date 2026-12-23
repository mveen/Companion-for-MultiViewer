<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { syncChip } from "../configView";
  import { formatClock } from "../i18n/format";
  import { i18n } from "../i18n/i18n.svelte";
  import { live } from "../live.svelte";
  import { settings } from "../settings.svelte";
  import { core } from "./core.svelte";
  import Switch from "./Switch.svelte";

  const chip = $derived(syncChip(settings.value.syncEnabled, live.sync?.state));
  const syncWarn = $derived(settings.value.syncEnabled && chip.tone === "warn");
  const mvConnected = $derived(live.connection?.kind === "connected");
  const canSyncNow = $derived(!!live.sync && ["ready", "paused", "failed"].includes(live.sync.state));

  const syncText = $derived.by(() => {
    const s = live.sync;
    if (!s) return i18n.t("status.connecting");
    const lead = s.following ?? s.lead;
    const instead =
      s.following && s.following.trim().toUpperCase() !== s.lead.trim().toUpperCase()
        ? ` ${i18n.t("sync.instead", { lead: s.lead, following: s.following })}`
        : "";
    if (s.state === "ready") {
      const key = s.followers === 0 ? "sync.readyAlone" : s.followers === 1 ? "sync.readyOne" : "sync.ready";
      return i18n.t(key, { n: s.followers, lead }) + instead;
    }
    return i18n.t(`sync.${s.state}`, { lead }) + instead;
  });
  const lastSync = $derived(
    live.sync?.lastSync
      ? i18n.t("sync.last", { time: formatClock(live.sync.lastSync, i18n.locale, { seconds: true }) })
      : "",
  );
  const leadOptions = $derived([...new Set([settings.value.syncLead, "F1 LIVE", ...(live.sync?.titles ?? [])])]);

  async function syncNow() {
    core.error = "";
    try {
      await invoke("sync_now");
    } catch (e) {
      if (String(e) !== "noPlayers") core.error = String(e);
    }
  }
</script>

<section class="panel page sync" aria-labelledby="sync-title">
  <h2 id="sync-title">{i18n.t("sync.title")}</h2>
  <p class="intro">{i18n.t("sync.hint")}</p>
  <div class="row">
    <span id="sync-on">{i18n.t("sync.switch")}</span>
    <Switch on={settings.value.syncEnabled} labelledby="sync-on" onclick={() => settings.update({ syncEnabled: !settings.value.syncEnabled })} />
  </div>
  <div class="row">
    <label for="s-lead">{i18n.t("sync.lead")}</label>
    <div class="inline lead">
      <div class="select">
        <select id="s-lead" value={settings.value.syncLead} onchange={(e) => settings.update({ syncLead: e.currentTarget.value })}>
          {#each leadOptions as title (title)}
            <option value={title}>{title}</option>
          {/each}
        </select>
      </div>
      {#if canSyncNow}<button class="ghost" onclick={syncNow}>{i18n.t("sync.now")}</button>{/if}
    </div>
  </div>
  <!-- Without MultiViewer the bar at the top already says what to do. -->
  {#if settings.value.syncEnabled && mvConnected}
    <p class="say" class:ok={chip.tone === "ok"} class:warn={syncWarn} role="status">
      <span class="dot"></span>
      <span>{syncText}{#if lastSync && !syncWarn}<br />{lastSync}{/if}</span>
    </p>
  {/if}
</section>

<style>
  .lead {
    flex: 0 1 320px;
    justify-content: flex-end;
  }
  .lead .select {
    flex: 1 1 140px;
  }
</style>
