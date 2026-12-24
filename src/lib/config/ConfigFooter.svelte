<script lang="ts">
  import { buildInfo, builtAtLabel, sourceLabel, versionLabel } from "../buildInfo";
  import { FOOTER_ICONS } from "../configIcons";
  import { i18n } from "../i18n/i18n.svelte";
  import { settings } from "../settings.svelte";
  import { updater } from "../updater.svelte";
  import { backup } from "./backup.svelte";
  import { core } from "./core.svelte";
  import Icon from "./Icon.svelte";
  import Switch from "./Switch.svelte";
  import type { View } from "./view";

  let { showView }: { showView: (view: View) => void } = $props();

  // Which build is running, so you can tell branches and PRs apart while testing.
  const buildSource = $derived(sourceLabel(buildInfo, i18n.t("config.build.localChanges")));
  const buildDate = $derived(builtAtLabel(buildInfo, i18n.locale));
</script>

<footer>
  <p class="build">
    <span>{i18n.t("config.title")}</span>
    <span>{versionLabel(buildInfo)}</span>
    {#if buildDate}<span>{i18n.t("config.build.builtAt", { date: buildDate })}</span>{/if}
    {#if buildSource}<span>{buildSource}</span>{/if}
  </p>
  <div class="footer-actions">
    <span class="with-switch" title={i18n.t("update.atStartupHint")}>
      <Switch on={settings.value.checkUpdates} labelledby="updates-at-start" onclick={() => settings.update({ checkUpdates: !settings.value.checkUpdates })} />
      <span id="updates-at-start">{i18n.t("update.atStartup")}</span>
    </span>
    <span class="with-switch" title={i18n.t("update.testVersionsHint")}>
      <Switch on={settings.value.testVersions} labelledby="test-versions" onclick={() => updater.setTestVersions(!settings.value.testVersions)} />
      <span id="test-versions">{i18n.t("update.testVersions")}</span>
    </span>
    <button class="link" onclick={() => void updater.look(true)}><Icon d={FOOTER_ICONS.updates} size={17} />{i18n.t("update.checkNow")}</button>
    <button class="link" disabled={core.busy} title={i18n.t("backup.exportHint")} onclick={() => backup.export()}><Icon d={FOOTER_ICONS.exportSettings} size={17} />{i18n.t("backup.export")}</button>
    <button class="link" disabled={core.busy} title={i18n.t("backup.importHint")} onclick={() => backup.import()}><Icon d={FOOTER_ICONS.importSettings} size={17} />{i18n.t("backup.import")}</button>
    <button class="link" id="open-shortcuts" onclick={() => showView("shortcuts")}><Icon d={FOOTER_ICONS.shortcuts} size={17} />{i18n.t("shortcuts.open")}</button>
    <button class="link" id="open-about" onclick={() => showView("about")}><Icon d={FOOTER_ICONS.about} size={17} />{i18n.t("about.open")}</button>
  </div>
</footer>

<style>
  footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px 16px;
    padding-top: 12px;
    border-top: 1px solid var(--c-line);
  }
  .build {
    font-size: 12px;
    color: var(--c-muted);
    font-variant-numeric: tabular-nums;
    /* Selectable, so you can copy it into a bug report. */
    -webkit-user-select: text;
    user-select: text;
    cursor: text;
  }
  .build span + span::before {
    content: " · ";
  }
  .footer-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
  }
  .footer-actions .link {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .footer-actions .link :global(svg) {
    flex: none;
  }
  .with-switch {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--c-soft);
  }
</style>
