<script lang="ts">
  // The one place that says how it goes: is MultiViewer there, is there a session, and
  // what starts by itself. The pages below only add what you can do about their own part.
  import { dataIssueBar, readDataIssues, readSessionType, syncChip, type Tone } from "../configView";
  import { STATUS_ICONS } from "../configIcons";
  import { i18n } from "../i18n/i18n.svelte";
  import { live } from "../live.svelte";
  import { settings } from "../settings.svelte";
  import { updater } from "../updater.svelte";
  import Icon from "./Icon.svelte";
  import { multiviewer } from "./multiviewer.svelte";
  import { setups } from "./setups.svelte";

  type Bar = { tone: Tone; title: string; detail: string };

  const chip = $derived(syncChip(settings.value.syncEnabled, live.sync?.state));
  const dataBar = $derived(dataIssueBar(readDataIssues(live.dataIssues)));

  /** What begins by itself once there is a session; "" when both are switched off. */
  const next = $derived.by(() => {
    const { autoProfile, syncEnabled } = settings.value;
    if (autoProfile && syncEnabled) return i18n.t("config.bar.thenBoth");
    if (autoProfile) return i18n.t("config.bar.thenSetup");
    return syncEnabled ? i18n.t("config.bar.thenSync") : "";
  });
  const opened = $derived(setups.auto.state === "open" || setups.auto.state === "opened" ? i18n.t("config.bar.setupOpened", { name: setups.auto.name }) : "");

  const bar = $derived.by((): Bar => {
    const c = live.connection;
    const say = (...parts: string[]) => parts.filter(Boolean).join(" ");
    // MultiViewer answers, but not as Companion expects: say so instead of letting windows go quiet.
    if (dataBar) {
      const parts = dataBar.parts.map((key) => i18n.t(key)).join(", ");
      return { tone: "warn", title: i18n.t(dataBar.title), detail: i18n.t(dataBar.detail, { parts }) };
    }
    if (c?.kind === "disconnected") {
      if (multiviewer.state === "starting") return { tone: "off", title: i18n.t("config.bar.starting"), detail: "" };
      if (multiviewer.state === "slow") return { tone: "off", title: i18n.t("config.bar.starting"), detail: i18n.t("config.bar.slow") };
      const what = i18n.t(multiviewer.state === "notFound" ? "config.bar.notFound" : "config.bar.waiting");
      return { tone: "warn", title: i18n.t("config.bar.notRunning"), detail: say(what, next) };
    }
    if (c?.kind === "waitingForSession") return { tone: "warn", title: i18n.t("config.bar.noSessionTitle"), detail: say(i18n.t("config.bar.noSession"), next) };
    if (c?.kind !== "connected") return { tone: "off", title: i18n.t("status.connecting"), detail: "" };
    const kind = readSessionType(live.sessionType)?.kind;
    return {
      tone: settings.value.syncEnabled && chip.tone === "warn" ? "warn" : "ok",
      title: kind ? i18n.t("config.bar.connectedTo", { session: i18n.t(`config.profile.${kind}`) }) : i18n.t("config.status.connected"),
      detail: say(opened, `${i18n.t(chip.key)}.`),
    };
  });
</script>

<div class="bar {bar.tone}" role="status">
  <span class="bar-icon"><Icon d={STATUS_ICONS[bar.tone]} size={26} /></span>
  <div class="grow">
    <p class="title">{bar.title}</p>
    {#if bar.detail}<p>{bar.detail}</p>{/if}
  </div>
  {#if dataBar?.updateHelps}<button class="link bar-action" onclick={() => void updater.look(true)}>{i18n.t("update.checkNow")}</button>
  {:else if live.connection?.kind === "disconnected" && multiviewer.state !== "starting"}<button class="link bar-action" onclick={() => void multiviewer.start()}>{i18n.t("config.bar.start")}</button>{/if}
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 16px;
    border: 1.5px solid var(--c-line);
    border-radius: 10px;
    background: var(--c-card);
    color: var(--c-soft);
  }
  .bar-icon {
    flex: none;
    line-height: 0;
  }
  .title {
    font-size: 16px;
    font-weight: 600;
  }
  .bar.warn .bar-action {
    flex: none;
    color: inherit;
    text-decoration: underline;
    white-space: nowrap;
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
