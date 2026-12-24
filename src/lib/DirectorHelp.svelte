<script lang="ts">
  // "How the director works" in the configuration window: every reason in the order the
  // director weighs them, when it cuts in, and how a switch goes. The switches are the
  // same as in the Director window (settings.directorTriggers).
  import Subpage from "./config/Subpage.svelte";
  import Switch from "./config/Switch.svelte";
  import { TRIGGERS, type Trigger } from "./director";
  import { triggerText, whenText } from "./directorText";
  import type { MessageKey } from "./i18n/locales/en";
  import { i18n } from "./i18n/i18n.svelte";
  import { settings } from "./settings.svelte";

  let { onback }: { onback: () => void } = $props();

  function toggle(t: Trigger) {
    settings.update({ directorTriggers: { ...settings.value.directorTriggers, [t]: !settings.value.directorTriggers[t] } });
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") onback();
  }

</script>

<svelte:window {onkeydown} />

<Subpage titleId="dh-title" {onback}>
  <section class="card" aria-labelledby="dh-title">
    <h2 id="dh-title">{i18n.t("director.help.title")}</h2>
    <p>{i18n.t("director.help.intro")}</p>
  </section>

  <section class="card" aria-labelledby="dh-order">
    <h2 id="dh-order">{i18n.t("director.help.order")}</h2>
    <ol>
      {#each TRIGGERS as t, i (t)}
        <li>
          <span class="n">{i + 1}</span>
          <div class="text">
            <span class="name" id={`dh-${t}`}>{triggerText(t, settings.value.battle.nowGap)}</span>
            <small>{i18n.t(`director.help.${t}` as MessageKey)}</small>
          </div>
          {#if whenText(t)}<span class={["when", { urgent: whenText(t) === i18n.t("director.help.urgent") }]}>{whenText(t)}</span>{:else}<span></span>{/if}
          <Switch on={settings.value.directorTriggers[t]} labelledby={`dh-${t}`} onclick={() => toggle(t)} />
        </li>
      {/each}
    </ol>
  </section>

  <section class="card" aria-labelledby="dh-rules">
    <h2 id="dh-rules">{i18n.t("director.help.rules")}</h2>
    <ul class="rules">
      <li>{i18n.t("director.help.rule.urgent")}</li>
      <li>{i18n.t("director.help.rule.waits")}</li>
      <li>{i18n.t("director.help.rule.quiet")}</li>
      <li>{i18n.t("director.help.rule.skip")}</li>
    </ul>
  </section>

  <section class="card" aria-labelledby="dh-switch">
    <h2 id="dh-switch">{i18n.t("director.help.switch")}</h2>
    <p>{i18n.t("director.help.switch.text")}</p>
  </section>
</Subpage>

<style>
  .rules {
    max-width: 90ch;
    color: var(--c-soft);
  }
  ol,
  .rules {
    margin: 0;
    padding: 0;
  }
  .rules {
    padding-left: 1.2em;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  ol {
    list-style: none;
  }
  ol li {
    display: grid;
    grid-template-columns: 2em 1fr auto auto;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
    border-top: 1px solid var(--c-line);
  }
  ol li:first-child {
    border-top: 0;
  }
  .n {
    color: var(--c-soft);
    font-variant-numeric: tabular-nums;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  small {
    color: var(--c-soft);
  }
  .when {
    padding: 2px 8px;
    border: 1px solid var(--c-line);
    border-radius: 2px;
    color: var(--c-soft);
    font-size: 12px;
    white-space: nowrap;
  }
  .when.urgent {
    border-color: var(--c-accent-line);
    color: var(--c-text);
  }
</style>
