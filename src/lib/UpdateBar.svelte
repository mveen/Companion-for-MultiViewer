<script lang="ts">
  // The update bar at the top of the configuration window: says that a newer
  // version is available and installs it only when you press Install.
  import { buildInfo } from "./buildInfo";
  import { i18n } from "./i18n/i18n.svelte";
  import { updater } from "./updater.svelte";
  import { barVisible, failureHint, megabytes, progressPercent, versionName } from "./updates";

  const phase = $derived(updater.phase);
  const current = $derived(versionName(buildInfo.version));
  let notesOpen = $state(false);
  const tone = $derived(
    phase.kind === "failed" ? "warn" : phase.kind === "upToDate" ? "ok" : phase.kind === "idle" || phase.kind === "checking" ? "" : "new",
  );
  const percent = $derived(phase.kind === "downloading" ? progressPercent(phase.received, phase.total) : null);
</script>

<div class="announce" role="status">
{#if barVisible(phase)}
  <section class="update {tone}" aria-label={i18n.t("update.title")}>
    <span class="dot"></span>
    <div class="text">
      {#if phase.kind === "checking"}
        <p>{i18n.t("update.checking")}</p>
      {:else if phase.kind === "upToDate"}
        <p><b>{i18n.t("update.upToDate")}</b> {i18n.t("update.youHave", { version: current })}</p>
        {#if phase.testFailed}<p>{i18n.t("update.noTestVersion")}</p>{/if}
      {:else if phase.kind === "available"}
        <p>
          <b>{i18n.t(phase.test ? "update.testAvailable" : "update.available")}</b>
          {i18n.t("update.availableDetail", { version: versionName(phase.version), current })}
        </p>
        {#if phase.notes}
          <button class="link" aria-expanded={notesOpen} onclick={() => (notesOpen = !notesOpen)}>
            {notesOpen ? i18n.t("update.hideNotes") : i18n.t("update.showNotes")}
          </button>
          {#if notesOpen}<p class="notes selectable">{phase.notes}</p>{/if}
        {/if}
      {:else if phase.kind === "downloading"}
        <p>
          <b>{i18n.t("update.downloading", { version: versionName(phase.version) })}</b>
          <!-- The bar below says it too; reading out every per cent would never stop. -->
          <span aria-hidden="true">{percent === null ? i18n.t("update.megabytes", { mb: megabytes(phase.received) }) : `${percent}%`}</span>
        </p>
        <progress max="100" value={percent ?? undefined} aria-label={i18n.t("update.progress")}></progress>
      {:else if phase.kind === "restarting"}
        <p><b>{i18n.t("update.restarting")}</b></p>
      {:else if phase.kind === "failed"}
        <p>
          <b>{phase.step === "check" ? i18n.t("update.failedCheck") : i18n.t("update.failedInstall")}</b>
          {i18n.t(failureHint(phase.step, phase.message))}
        </p>
        <p class="technical selectable">{phase.message}</p>
      {/if}
    </div>
    <div class="actions">
      {#if phase.kind === "available"}
        <button class="ghost" onclick={() => updater.dismiss()}>{i18n.t("update.notNow")}</button>
        <button class="primary" onclick={() => void updater.install()}>{i18n.t("update.install")}</button>
      {:else if phase.kind === "failed"}
        <button class="ghost" onclick={() => updater.dismiss()}>{i18n.t("update.close")}</button>
        {#if phase.step === "check"}
          <button class="primary" onclick={() => void updater.look(true)}>{i18n.t("update.retry")}</button>
        {/if}
      {:else if phase.kind === "upToDate"}
        <button class="ghost" onclick={() => updater.dismiss()}>{i18n.t("update.close")}</button>
      {/if}
    </div>
  </section>
{/if}
</div>

<style>
  .update {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 10px 14px;
    border: 1px solid var(--c-line);
    border-radius: 8px;
    background: var(--c-card);
    color: var(--c-soft);
  }
  .update.new {
    background: var(--c-sel);
    border-color: var(--c-accent-line);
    color: var(--c-text);
  }
  .update.ok {
    background: var(--c-ok-bg);
    border-color: var(--c-ok-line);
    color: var(--c-ok-text);
  }
  .update.warn {
    background: var(--c-warn-bg);
    border-color: var(--c-warn-line);
    color: var(--c-warn-text);
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    margin-top: 7px;
    border-radius: 50%;
    background: var(--c-off);
  }
  .new > .dot {
    background: var(--c-accent-line);
  }
  .ok > .dot {
    background: var(--c-ok-line);
  }
  .warn > .dot {
    background: var(--c-warn-dot);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 6px;
  }
  .text p {
    margin: 0;
    line-height: 1.45;
  }
  b {
    font-weight: 600;
  }
  .notes {
    white-space: pre-line;
    font-size: 13px;
  }
  .technical {
    font-size: 12px;
    opacity: 0.8;
    overflow-wrap: anywhere;
  }
  .selectable {
    -webkit-user-select: text;
    user-select: text;
    cursor: text;
  }
  progress {
    width: 100%;
    height: 6px;
    accent-color: var(--c-accent);
  }
  .actions {
    flex: none;
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .actions:empty {
    display: none;
  }
  .primary,
  .ghost {
    height: 32px;
    padding: 0 12px;
    border-radius: 6px;
    white-space: nowrap;
    font: inherit;
    cursor: pointer;
  }
  .primary {
    background: var(--c-accent);
    border: 1px solid var(--c-accent);
    color: var(--c-on-accent);
    font-weight: 600;
  }
  .ghost {
    background: var(--c-card);
    border: 1px solid var(--c-btn-line);
    color: var(--c-text);
  }
  .link {
    justify-self: start;
    padding: 0;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    font-size: 13px;
    text-decoration: underline;
    cursor: pointer;
  }
  @media (max-width: 560px) {
    .update {
      flex-wrap: wrap;
    }
    .actions {
      width: 100%;
      justify-content: flex-end;
    }
  }
</style>
