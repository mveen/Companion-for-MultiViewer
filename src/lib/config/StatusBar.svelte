<script lang="ts">
  import { dataIssueBar, readDataIssues, syncChip } from "../configView";
  import { i18n } from "../i18n/i18n.svelte";
  import { live } from "../live.svelte";
  import { settings } from "../settings.svelte";
  import { updater } from "../updater.svelte";

  const chip = $derived(syncChip(settings.value.syncEnabled, live.sync?.state));
  /** The one status line under the title: MultiViewer first, then keeping in sync. */
  const dataBar = $derived(dataIssueBar(readDataIssues(live.dataIssues)));
  const bar = $derived.by(() => {
    const c = live.connection;
    // MultiViewer answers, but not as Companion expects: say so instead of letting windows go quiet.
    if (dataBar) {
      const parts = dataBar.parts.map((key) => i18n.t(key)).join(", ");
      return { tone: "warn", title: i18n.t(dataBar.title), detail: i18n.t(dataBar.detail, { parts }) };
    }
    if (c?.kind === "disconnected") return { tone: "warn", title: i18n.t("status.waiting"), detail: i18n.t("config.bar.waiting") };
    if (c?.kind === "waitingForSession") return { tone: "warn", title: i18n.t("status.noSession"), detail: i18n.t("config.bar.noSession") };
    if (c?.kind !== "connected") return { tone: "off", title: i18n.t("status.connecting"), detail: "" };
    return { tone: settings.value.syncEnabled && chip.tone === "warn" ? "warn" : "ok", title: i18n.t("config.status.connected"), detail: i18n.t(chip.key) };
  });
</script>

<p class="bar {bar.tone}" role="status">
  <span class="dot"></span>
  <span><b>{bar.title}.</b>{#if bar.detail}{" "}{bar.detail}{/if}</span>
  {#if dataBar}<button class="link bar-action" onclick={() => void updater.look(true)}>{i18n.t("update.checkNow")}</button>{/if}
</p>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: -4px;
    padding: 9px 14px;
    border: 1px solid var(--c-line);
    border-radius: 8px;
    background: var(--c-card);
    color: var(--c-soft);
  }
  p.bar.warn .bar-action {
    flex: none;
    margin-left: auto;
    color: inherit;
    text-decoration: underline;
    white-space: nowrap;
  }
  .bar b {
    font-weight: 600;
  }
  .bar.ok {
    background: var(--c-ok-bg);
    border-color: var(--c-ok-line);
    color: var(--c-ok-text);
  }
  .bar.warn {
    background: var(--c-warn-bg);
    border-color: var(--c-warn-line);
    color: var(--c-warn-text);
  }
</style>
