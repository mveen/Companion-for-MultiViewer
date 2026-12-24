<script lang="ts">
  // The part "Report a problem" of the About view: makes the report (problemReport.ts),
  // shows all of it, and copies it when the user says so. Sends nothing.
  import { invoke } from "@tauri-apps/api/core";
  import { tick } from "svelte";
  import { PROBLEM_FORM_URL } from "./about";
  import { buildInfo } from "./buildInfo";
  import { copyTextOf } from "./clipboard";
  import { core } from "./config/core.svelte";
  import { lights } from "./config/lights.svelte";
  import { phone } from "./config/phone.svelte";
  import { i18n } from "./i18n/i18n.svelte";
  import { live } from "./live.svelte";
  import { problemReport, type ReportData } from "./problemReport";
  import { settings } from "./settings.svelte";

  let report = $state("");
  let busy = $state(false);
  let copied = $state<"" | "yes" | "no">("");
  let preview = $state<HTMLElement>();

  async function make() {
    busy = true;
    copied = "";
    // Without the logs the rest is still worth having; the report says that they are missing.
    const data = await invoke<ReportData>("problem_report_data").catch(() => null);
    await Promise.all([core.refresh(), phone.refresh()]);
    report = problemReport({
      now: new Date(),
      build: buildInfo,
      locale: i18n.locale,
      data,
      connection: live.connection,
      sessionType: live.sessionType,
      dataIssues: live.dataIssues,
      sync: live.sync,
      windows: core,
      setups: core.setups.length,
      phone: phone.status,
      lights: lights.status,
      settings: settings.value,
    });
    busy = false;
    await tick();
    preview?.focus();
  }

  async function copy() {
    if (!preview) return;
    // Empty first, so that a second time is said aloud too.
    copied = "";
    copied = (await copyTextOf(preview)) ? "yes" : "no";
  }
</script>

<p>{i18n.t("report.intro")}</p>
<p>{i18n.t("report.leftOut")}</p>
{#if report}
  <h3 id="report-preview">{i18n.t("report.preview")}</h3>
  <!-- With the keyboard you scroll it only when it has the focus. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <pre tabindex="0" role="region" aria-labelledby="report-preview" bind:this={preview}>{report}</pre>
{/if}
<div class="actions">
  {#if report}<button onclick={copy} disabled={busy}>{i18n.t("report.copy")}</button>{/if}
  <button onclick={make} disabled={busy}>{i18n.t(report ? "report.again" : "report.make")}</button>
  <p class={["said", { bad: copied === "no" }]} role="status">
    {#if copied === "yes"}✓ {i18n.t("report.copied")}{:else if copied === "no"}{i18n.t("report.copyFailed")}{/if}
  </p>
</div>
<p class="hint">{i18n.t("report.nothingSent")}</p>
<p class="hint form">{i18n.t("report.form")}: <span class="mono">{PROBLEM_FORM_URL}</span></p>

<style>
  p,
  h3 {
    margin: 0;
    max-width: 80ch;
    color: var(--c-soft);
  }
  h3 {
    font-size: 12px;
    color: var(--c-text);
  }
  pre {
    margin: 0;
    padding: 10px 12px;
    max-height: 320px;
    overflow: auto;
    background: var(--c-field);
    border: 1px solid var(--c-line);
    border-radius: 2px;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 11px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--c-soft);
    -webkit-user-select: text;
    user-select: text;
    cursor: text;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 10px;
  }
  button {
    min-height: 32px;
    padding: 0 14px;
    font: inherit;
    color: var(--c-text);
    background: var(--c-card);
    border: 1px solid var(--c-btn-line);
    border-radius: 2px;
    cursor: pointer;
  }
  button:disabled {
    color: var(--c-off-text);
    background: var(--c-off-bg);
    border-color: var(--c-off-bg);
    cursor: default;
  }
  button:focus-visible,
  pre:focus-visible {
    outline: 2px solid var(--c-focus);
    outline-offset: 2px;
  }
  .said {
    font-size: 13px;
  }
  .said.bad {
    color: var(--c-error);
  }
  .hint {
    font-size: 12px;
    color: var(--c-muted);
  }
  .form {
    max-width: none;
    overflow-wrap: anywhere;
    -webkit-user-select: text;
    user-select: text;
    cursor: text;
  }
  .mono {
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
  }
</style>
