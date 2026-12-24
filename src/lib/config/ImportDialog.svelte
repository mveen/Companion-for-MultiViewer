<script lang="ts">
  // "Replace all settings?": asked before an import.
  import { formatDateTime } from "../i18n/format";
  import { i18n } from "../i18n/i18n.svelte";
  import { backup } from "./backup.svelte";

  let dialog = $state<HTMLDialogElement>();

  $effect(() => {
    if (backup.pending && dialog && !dialog.open) dialog.showModal();
    if (!backup.pending && dialog?.open) dialog.close();
  });
</script>

<dialog class="cfg confirm" bind:this={dialog} aria-labelledby="confirm-title" oncancel={() => (backup.pending = null)}>
  {#if backup.pending}
    {const s = $derived(backup.pending.parsed.summary)}
    <h2 id="confirm-title">{i18n.t("backup.confirmTitle")}</h2>
    <p>{i18n.t("backup.confirmText", { name: backup.pending.name })}</p>
    <ul>
      {#if s.exported}<li>{i18n.t("backup.confirmExported", { date: formatDateTime(s.exported, i18n.locale) })}{#if s.version}{" · "}{s.version}{/if}</li>{/if}
      <li>{i18n.t("backup.confirmSetups", { count: String(s.setups) })}</li>
      <li>{i18n.t("backup.confirmWindows", { count: String(s.windows) })}</li>
    </ul>
    <p class="warning-text">{i18n.t("backup.confirmUndo")}</p>
    <div class="confirm-actions">
      <button class="ghost" onclick={() => (backup.pending = null)}>{i18n.t("backup.cancel")}</button>
      <button class="ghost danger" onclick={() => backup.confirm()}>{i18n.t("backup.replace")}</button>
    </div>
  {/if}
</dialog>

<style>
  .confirm {
    max-width: 460px;
    padding: 20px 22px;
    border: 1px solid var(--c-line);
    border-radius: 10px;
    background: var(--c-card);
    color: var(--c-text);
    font-size: 14px;
    line-height: 1.45;
  }
  .confirm::backdrop {
    background: rgb(0 0 0 / 0.45);
  }
  .confirm h2 {
    margin: 0 0 8px;
    font-size: 18px;
  }
  .confirm p,
  .confirm ul {
    margin: 0 0 10px;
  }
  .confirm ul {
    padding-left: 18px;
    color: var(--c-soft);
  }
  .confirm .warning-text {
    color: var(--c-warn-text);
  }
  .confirm-actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 14px;
  }
</style>
