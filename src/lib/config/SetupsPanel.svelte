<script lang="ts">
  import { driverSlot, PROFILE_KINDS, type SetupSummary } from "../configView";
  import { i18n } from "../i18n/i18n.svelte";
  import { settings } from "../settings.svelte";
  import type { WindowName } from "../windows";
  import { core } from "./core.svelte";
  import { setups } from "./setups.svelte";
  import Switch from "./Switch.svelte";

  let saveButton = $state<HTMLButtonElement>();
  let line = "none";
  // The line for saving or deleting closes with the button in it: take the keyboard back to the panel.
  $effect(() => {
    if (line !== "none" && setups.mode === "none" && document.activeElement === document.body) saveButton?.focus();
    line = setups.mode;
  });

  function setupLabel(s: SetupSummary): string {
    const parts = [s.name];
    if (s.session) parts.push(i18n.t(`config.profile.${s.session}`));
    let text = parts.join(" · ");
    if (!s.screensMatch) text += ` (${i18n.t("config.setup.otherScreens")})`;
    return text;
  }

  function windowName(label: string): string {
    const slot = driverSlot(label);
    return slot === null ? i18n.t(`config.window.${label as WindowName}`) : `${i18n.t("config.window.driver")} ${slot}`;
  }
</script>

<section class="panel page setups" aria-labelledby="setup-title">
  <span class="unseen" role="status">{setups.justSaved ? i18n.t("config.setup.saved") : ""}</span>
  <h2 id="setup-title">{i18n.t("config.setup")}</h2>
  <p class="intro">{i18n.t("config.setup.hint")}</p>
  <div class="setup-row">
    <div class="select setup-select">
      <select aria-labelledby="setup-title" value={setups.current?.name ?? ""} onchange={(e) => { setups.chosen = e.currentTarget.value; setups.mode = "none"; }}>
        <option value="" disabled>{core.setups.length === 0 ? i18n.t("config.setup.none") : i18n.t("config.setup.pick")}</option>
        {#each core.setups as s (s.name)}
          <option value={s.name}>{setupLabel(s)}</option>
        {/each}
      </select>
    </div>
    <div class="group">
      <button class="primary" disabled={core.busy || !setups.current} onclick={() => setups.open(setups.chosen)}>{i18n.t("config.setup.open")}</button>
      <button class={["ghost", { active: setups.mode === "save" || setups.justSaved !== "" }]} bind:this={saveButton} disabled={core.busy} title={core.shownCount === 0 ? i18n.t("config.setup.saveFirst") : undefined} onclick={() => setups.startSaving()}>
        {setups.justSaved ? `✓ ${i18n.t("config.setup.saved")}` : i18n.t("config.setup.saveAs")}
      </button>
      <button class="ghost icon" disabled={core.busy || !setups.current} aria-label={i18n.t("config.setup.delete")} title={i18n.t("config.setup.delete")} onclick={() => (setups.mode = "delete")}>
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" /></svg>
      </button>
    </div>
  </div>

  {#if setups.mode === "save"}
    <form class="setup-row sub" onsubmit={(e) => { e.preventDefault(); void setups.save(); }}>
      <label for="setup-name">{i18n.t("config.setup.name")}</label>
      <!-- svelte-ignore a11y_autofocus -->
      <input id="setup-name" class="text" type="text" maxlength="60" autofocus placeholder={i18n.t("config.setup.namePlaceholder")} bind:value={setups.saveName} />
      <div class="select session-select">
        <select aria-label={i18n.t("config.setup.session")} title={i18n.t("config.setup.autoHint")} bind:value={setups.saveSession}>
          <option value="">{i18n.t("config.setup.anySession")}</option>
          {#each PROFILE_KINDS as kind (kind)}
            <option value={kind}>{i18n.t("config.setup.forSession", { session: i18n.t(`config.profile.${kind}`) })}</option>
          {/each}
        </select>
      </div>
      <div class="group">
        <button class="primary" type="submit" disabled={!setups.saveName.trim() || core.shownCount === 0}>{setups.saveReplaces ? i18n.t("config.setup.replace") : i18n.t("config.setup.save")}</button>
        <button class="ghost" type="button" onclick={() => (setups.mode = "none")}>{i18n.t("config.setup.cancel")}</button>
      </div>
    </form>
    <p class="muted">{core.shownCount === 0 ? i18n.t("config.setup.saveFirst") : i18n.t("config.setup.saveHint")}</p>
    <div class="row">
      <span id="setup-players">
        {i18n.t("config.setup.players")}
        <small class="row-note">{setups.playersOpen.length > 0 ? i18n.t("config.setup.playersOpen", { names: setups.playersOpen.join(", ") }) : i18n.t("config.setup.playersNone")}</small>
        <small class="row-note">{i18n.t("config.setup.playersHint")}</small>
      </span>
      <Switch on={setups.savePlayers} labelledby="setup-players" onclick={() => (setups.savePlayers = !setups.savePlayers)} />
    </div>
  {:else if setups.mode === "delete" && setups.current}
    <div class="setup-row sub">
      <span>{i18n.t("config.setup.deleteAsk", { name: setups.current.name })}</span>
      <div class="group">
        <button class="ghost danger" onclick={() => setups.delete()}>{i18n.t("config.setup.delete")}</button>
        <button class="ghost" onclick={() => (setups.mode = "none")}>{i18n.t("config.setup.cancel")}</button>
      </div>
    </div>
  {/if}

  {#if setups.mode === "none" && setups.current}
    <p class="muted">{setups.current.windows.map(windowName).join(", ")}</p>
    {#if setups.current.players.length > 0}<p class="muted">{i18n.t("config.setup.playersList", { names: setups.current.players.join(", ") })}</p>{/if}
  {/if}
  {#if setups.arranging.state !== "idle"}
    <p class={["say", { warn: setups.playersNeedAttention }]} role="status">
      <span class="dot"></span>
      <span>
        {#if setups.arranging.state === "busy"}{i18n.t("config.setup.playersBusy")}
        {:else if setups.arranging.state === "waiting"}{i18n.t("config.setup.playersWaiting")}
        {:else if setups.arranging.state === "missing"}{i18n.t("config.setup.playersMissing", { names: setups.arranging.names.join(", ") })}
        {:else}{i18n.t("config.setup.playersFailed")}{/if}
      </span>
    </p>
  {/if}

  <div class="row">
    <span id="setup-start">{i18n.t("config.setup.start")}<small class="row-note">{i18n.t("config.setup.startHint")}</small></span>
    <Switch on={settings.value.startMultiViewer} labelledby="setup-start" onclick={() => settings.update({ startMultiViewer: !settings.value.startMultiViewer })} />
  </div>
  <div class="row">
    <span id="setup-live">{i18n.t("config.setup.live")}<small class="row-note">{i18n.t("config.setup.liveHint")}</small></span>
    <Switch on={settings.value.openLiveSession} labelledby="setup-live" onclick={() => settings.update({ openLiveSession: !settings.value.openLiveSession })} />
  </div>
  <div class="row">
    <span id="setup-auto">{i18n.t("config.setup.auto")}<small class="row-note">{i18n.t("config.setup.autoHint")}</small></span>
    <Switch on={settings.value.autoProfile} labelledby="setup-auto" onclick={() => settings.update({ autoProfile: !settings.value.autoProfile })} />
  </div>
  <!-- What goes well, or what it waits for, is in the bar at the top. -->
  {#if setups.needsAttention}
    {const session = $derived("kind" in setups.auto ? i18n.t(`config.profile.${setups.auto.kind}`) : "")}
    <p class="say warn" role="status">
      <span class="dot"></span>
      <span>
        {#if setups.auto.state === "failed"}{i18n.t("config.setup.autoFailed", { session, name: setups.auto.name })}
        {:else if setups.auto.state === "unmarked"}{i18n.t("config.setup.autoUnmarked", { session })}
        {:else}{i18n.t("config.setup.autoOtherScreens", { session })}{/if}
      </span>
    </p>
  {/if}
</section>

<style>
  .text {
    flex: 1 1 120px;
    min-width: 0;
    height: 36px;
    box-sizing: border-box;
    padding: 0 10px;
    background: var(--c-field);
    color: var(--c-text);
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    font: inherit;
    -webkit-user-select: text;
    user-select: text;
  }
  .setup-select {
    flex: 1 1 200px;
  }
  /* As wide as its longest choice, in every language. */
  .session-select {
    flex: 0 1 auto;
    max-width: 100%;
  }
  .session-select select {
    width: auto;
    max-width: 100%;
  }
</style>
