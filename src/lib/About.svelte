<script lang="ts">
  // The About view in the configuration window: what Companion does with data,
  // which connections it makes, how it is protected and what it is built from.
  // The facts come from about.ts (checked against the code by about.test.ts) and
  // from licences.json, which every build makes anew (tools/licences.mjs).
  import { onMount } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import {
    CAPABILITIES,
    CONNECTIONS,
    CSP,
    PLACES,
    DOWNLOADS_URL,
    SOURCE_URL,
    STORED,
    UPDATE_KEY_ID,
    UPDATE_USER_AGENT,
    connectionText,
    filterPackages,
    licenceSummary,
    parseLicenceList,
    placePath,
    withLicence,
    type LicenceList,
    type LicencedPackage,
  } from "./about";
  import { buildInfo, builtAtLabel, versionLabel } from "./buildInfo";
  import { i18n } from "./i18n/i18n.svelte";
  import type { MessageKey } from "./i18n/core";
  import ProblemReport from "./ProblemReport.svelte";

  let { onback }: { onback: () => void } = $props();

  let list = $state<LicenceList | null>(null);
  let listState = $state<"loading" | "ready" | "missing">("loading");
  let query = $state("");
  /** A licence chosen with a chip above the list; "" = all. */
  let chosenLicence = $state("");
  /** Packages whose licence text is open, by "source:name@version". */
  let open = $state<Record<string, boolean>>({});
  let scroller = $state<HTMLElement>();
  /** The bar takes more lines in a narrow window; a section you jump to must stop below it. */
  let barHeight = $state(0);

  onMount(() => {
    scroller?.focus();
    let cancelled = false;
    fetch("/licences.json")
      .then((r) => (r.ok ? r.json() : null))
      .then((raw) => {
        if (cancelled) return;
        list = parseLicenceList(raw);
        listState = list ? "ready" : "missing";
      })
      .catch(() => {
        if (!cancelled) listState = "missing";
      });
    return () => {
      cancelled = true;
    };
  });

  const builtAt = $derived(builtAtLabel(buildInfo, i18n.locale));
  const all = $derived(list ? [...list.npm, ...list.rust] : []);
  const summary = $derived(licenceSummary(all));
  const npmShown = $derived(list ? withLicence(filterPackages(list.npm, query), chosenLicence) : []);
  const rustShown = $derived(list ? withLicence(filterPackages(list.rust, query), chosenLicence) : []);

  const SECTIONS = [
    { id: "about-summary", title: "about.summary.title" },
    { id: "about-report", title: "report.title" },
    { id: "about-connections", title: "about.conn.title" },
    { id: "about-storage", title: "about.store.title" },
    { id: "about-security", title: "about.security.title" },
    { id: "about-libraries", title: "about.libs.title" },
  ] as const satisfies readonly { id: string; title: MessageKey }[];

  const SUMMARY: MessageKey[] = [
    "about.summary.account",
    "about.summary.telemetry",
    "about.summary.updates",
    "about.summary.local",
    "about.summary.location",
  ];

  const SECURITY: MessageKey[] = [
    "about.security.csp",
    "about.security.permissions",
    "about.security.rust",
    "about.security.local",
    "about.security.files",
    "about.security.system",
    "about.security.signing",
  ];

  function jump(id: string) {
    document.getElementById(id)?.scrollIntoView({ block: "start", behavior: prefersReducedMotion.current ? "auto" : "smooth" });
  }

  const keyOf = (p: LicencedPackage) => `${p.source}:${p.name}@${p.version}`;

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onback();
    }
  }
</script>

<svelte:window {onkeydown} />

{#snippet packages(title: string, shown: LicencedPackage[], total: number)}
  <h3 class="libs-head">{title} <span class="count">· {shown.length === total ? total : `${shown.length}/${total}`}</span></h3>
  {#if shown.length === 0}
    <p class="hint">{i18n.t("about.libs.none")}</p>
  {:else}
    <ul class="libs">
      {#each shown as p (keyOf(p))}
        {const key = $derived(keyOf(p))}
        <li>
          <div class="lib-row">
            <span class="lib-name">{p.name}</span>
            <span class="lib-version">{p.version}</span>
            <span class="lib-licence">{p.licence || "?"}</span>
            <button
              class="link"
              aria-expanded={!!open[key]}
              onclick={() => (open = { ...open, [key]: !open[key] })}
            >{open[key] ? i18n.t("about.libs.hideText") : i18n.t("about.libs.showText")}</button>
          </div>
          {#if open[key]}
            <div class="lib-detail">
              {#if p.repository}<p class="mono selectable">{p.repository}</p>{/if}
              {#if p.texts.length === 0}
                <p class="hint">{i18n.t("about.libs.noText", { licence: p.licence || "?" })}</p>
              {:else}
                {#each p.texts as id (id)}
                  <pre class="licence-text selectable">{list?.texts[id] ?? ""}</pre>
                {/each}
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{/snippet}

<div class="about" bind:this={scroller} tabindex="-1" role="group" aria-labelledby="about-title" style:--bar="{barHeight}px">
  <div class="bar" bind:offsetHeight={barHeight}>
    <button class="back" onclick={onback}>
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
      {i18n.t("about.back")}
    </button>
    <nav aria-label={i18n.t("about.nav")}>
      {#each SECTIONS as s (s.id)}
        <button class="link" onclick={() => jump(s.id)}>{i18n.t(s.title)}</button>
      {/each}
    </nav>
  </div>

  <section class="card intro" aria-labelledby="about-title">
    <img class="logo" src="/app-icon.png" alt="" width="56" height="56" />
    <div class="grow">
      <h2 id="about-title">{i18n.t("about.title")}</h2>
      <p class="facts selectable">
        <span>{i18n.t("about.version")} {versionLabel(buildInfo)}</span>
        {#if builtAt}<span>{i18n.t("about.builtAt", { date: builtAt })}</span>{/if}
        <span>MIT</span>
      </p>
      <p>{i18n.t("about.intro")}</p>
      <p class="facts selectable"><span>{i18n.t("about.sourceCode")}: <span class="mono">{SOURCE_URL}</span></span></p>
      <p class="facts selectable"><span>{i18n.t("about.downloads")}: <span class="mono">{DOWNLOADS_URL}</span></span></p>
    </div>
  </section>

  <section class="card" id="about-summary" aria-labelledby="about-summary-title">
    <h2 id="about-summary-title">{i18n.t("about.summary.title")}</h2>
    <ul class="checks">
      {#each SUMMARY as key (key)}
        <li>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5" /></svg>
          <span>{i18n.t(key)}</span>
        </li>
      {/each}
    </ul>
  </section>

  <section class="card" id="about-report" aria-labelledby="about-report-title">
    <h2 id="about-report-title">{i18n.t("report.title")}</h2>
    <ProblemReport />
  </section>

  <section class="card" id="about-connections" aria-labelledby="about-conn-title">
    <h2 id="about-conn-title">{i18n.t("about.conn.title")}</h2>
    <p>{i18n.t("about.conn.intro")}</p>
    <div class="table-wrap">
      <table>
        <thead>
          <tr>
            <th scope="col">{i18n.t("about.conn.host")}</th>
            <th scope="col">{i18n.t("about.conn.when")}</th>
            <th scope="col">{i18n.t("about.conn.sends")}</th>
            <th scope="col">{i18n.t("about.conn.why")}</th>
            <th scope="col">{i18n.t("about.conn.credit")}</th>
          </tr>
        </thead>
        <tbody>
          {#each CONNECTIONS as c (c.key)}
            <tr>
              <th scope="row">
                <span class="conn-name">{i18n.t(connectionText(c.key, "name"))}</span>
                {#each c.hosts as host (host)}<span class="mono selectable host">{host}</span>{/each}
                <span class={["tag", { local: c.transport !== "https" }]}>{i18n.t(`about.conn.${c.transport}`)}</span>
              </th>
              <td>{i18n.t(connectionText(c.key, "when"))}</td>
              <td>{i18n.t(connectionText(c.key, "sends"), { agent: UPDATE_USER_AGENT })}</td>
              <td>{i18n.t(connectionText(c.key, "why"))}</td>
              <td>{i18n.t(connectionText(c.key, "credit"))}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <p class="hint">{i18n.t("about.conn.ip")}</p>
  </section>

  <section class="card" id="about-storage" aria-labelledby="about-store-title">
    <h2 id="about-store-title">{i18n.t("about.store.title")}</h2>
    <p>{i18n.t("about.store.intro")}</p>
    <div class="places">
      {#each PLACES as place (place)}
        <div class="place">
          <h3>{i18n.t(`about.store.place.${place}` as MessageKey)}</h3>
          {#if placePath(place)}<p class="mono selectable path">{placePath(place)}</p>{/if}
          {#if place === "cache"}
            <p class="hint">{i18n.t("about.store.cacheText")}</p>
          {:else}
            <dl>
              {#each STORED.filter((s) => s.place === place) as item (item.name)}
                <dt class="mono selectable">{item.name}</dt>
                <dd>{i18n.t(item.text)}</dd>
              {/each}
            </dl>
          {/if}
          {#if place === "support"}<p class="hint">{i18n.t("about.store.backupNote")}</p>{/if}
          {#if place === "logs"}<p class="hint">{i18n.t("about.store.logsNote")}</p>{/if}
        </div>
      {/each}
    </div>
  </section>

  <section class="card" id="about-security" aria-labelledby="about-security-title">
    <h2 id="about-security-title">{i18n.t("about.security.title")}</h2>
    <ul class="checks">
      {#each SECURITY as key (key)}
        <li>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l7 3v5c0 4.5-3 8.2-7 10-4-1.8-7-5.5-7-10V6z" /></svg>
          <span>{i18n.t(key)}</span>
        </li>
      {/each}
    </ul>
    <h3>{i18n.t("about.security.updateKey")}</h3>
    <p class="mono selectable">{UPDATE_KEY_ID}</p>
    <h3>{i18n.t("about.security.policy")}</h3>
    <pre class="code selectable">{CSP.split("; ").join(";\n")}</pre>
    <div class="caps">
      {#each [["about.security.config", CAPABILITIES.config], ["about.security.overlays", CAPABILITIES.overlays]] as const as [title, cap] (title)}
        <div class="place">
          <h3>{i18n.t(title)}</h3>
          <p class="hint">{i18n.t("about.security.permissionsLabel")}</p>
          <ul class="mono selectable perms">
            {#each cap.permissions as perm (perm)}<li>{perm}</li>{/each}
          </ul>
        </div>
      {/each}
      <div class="place">
        <h3>{i18n.t("about.security.extra")}</h3>
        {#each CAPABILITIES.extra as cap (cap.permissions[0])}
          <p class="hint">{cap.windows.map((w) => i18n.t(`window.${w}` as MessageKey)).join(", ")}</p>
          <ul class="mono selectable perms">
            {#each cap.permissions as perm (perm)}<li>{perm}</li>{/each}
          </ul>
        {/each}
      </div>
    </div>
  </section>

  <section class="card" id="about-libraries" aria-labelledby="about-libs-title">
    <h2 id="about-libs-title">{i18n.t("about.libs.title")}</h2>
    <p>{i18n.t("about.libs.intro")}</p>
    <p class="hint">{i18n.t("about.libs.system")}</p>
    {#if listState === "loading"}
      <p class="hint" role="status">{i18n.t("about.libs.loading")}</p>
    {:else if listState === "missing" || !list}
      <p class="notice" role="status">{i18n.t("about.libs.missing")}</p>
    {:else}
      <p><strong>{i18n.t("about.libs.count", { npm: list.npm.length, rust: list.rust.length })}</strong></p>
      <h3>{i18n.t("about.libs.licences")}</h3>
      <ul class="chips">
        {#each summary as s (s.licence)}
          <li><button class="chip" aria-pressed={chosenLicence === s.licence} onclick={() => (chosenLicence = chosenLicence === s.licence ? "" : s.licence)}>{s.licence} <span class="count">{s.count}</span></button></li>
        {/each}
      </ul>
      <input class="search" type="search" placeholder={i18n.t("about.libs.search")} aria-label={i18n.t("about.libs.search")} bind:value={query} />
      {@render packages(i18n.t("about.libs.web"), npmShown, list.npm.length)}
      {@render packages(i18n.t("about.libs.rust"), rustShown, list.rust.length)}
    {/if}
  </section>
</div>

<style>
  .about {
    display: flex;
    flex-direction: column;
    gap: 14px;
    outline: none;
  }
  .bar {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
    padding: 8px 0;
    background: var(--c-bg);
    border-bottom: 1px solid var(--c-line);
  }
  nav {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
  }
  button {
    font: inherit;
    cursor: pointer;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 0 12px;
    background: var(--c-accent);
    color: var(--c-on-accent);
    border: 1px solid var(--c-accent-line);
    border-radius: 2px;
    font-weight: 600;
  }
  .link {
    padding: 2px 0;
    background: none;
    border: none;
    color: var(--c-accent-line);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  :global(:root[data-theme="light"]) .link {
    color: var(--c-accent);
  }
  button:focus-visible,
  .search:focus-visible {
    outline: 2px solid var(--c-focus);
    outline-offset: 2px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px 18px;
    background: var(--c-card);
    border: 1px solid var(--c-line);
    border-radius: 2px;
    scroll-margin-top: calc(var(--bar) + 8px);
  }
  .intro {
    flex-direction: row;
    align-items: flex-start;
    gap: 16px;
  }
  .intro .grow {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .logo {
    flex: none;
    border-radius: 12px;
  }
  h2,
  h3,
  p,
  pre,
  ul,
  dl {
    margin: 0;
  }
  h2 {
    font-size: 14px;
  }
  h3 {
    font-size: 12px;
    margin-top: 4px;
  }
  p {
    max-width: 80ch;
    color: var(--c-soft);
  }
  .hint {
    font-size: 12px;
    color: var(--c-muted);
  }
  .notice {
    padding: 8px 10px;
    background: var(--c-warn-bg);
    border: 1px solid var(--c-warn-line);
    border-radius: 2px;
    color: var(--c-warn-text);
  }
  .facts {
    font-size: 12px;
    color: var(--c-muted);
    font-variant-numeric: tabular-nums;
  }
  .facts > span + span::before {
    content: " · ";
  }
  .mono {
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 12px;
  }
  .selectable {
    -webkit-user-select: text;
    user-select: text;
    cursor: text;
  }
  .checks {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .checks li {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    max-width: 90ch;
  }
  .checks svg {
    flex: none;
    margin-top: 2px;
    color: var(--c-ok-dot);
  }
  .table-wrap {
    overflow-x: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }
  th,
  td {
    text-align: left;
    vertical-align: top;
    padding: 8px 10px 8px 0;
    border-top: 1px solid var(--c-line);
    color: var(--c-soft);
  }
  thead th {
    border-top: none;
    color: var(--c-muted);
    font-weight: 500;
  }
  tbody th {
    font-weight: 400;
    min-width: 170px;
  }
  .conn-name {
    display: block;
    font-weight: 600;
    color: var(--c-text);
  }
  .host {
    display: block;
  }
  .tag {
    display: inline-block;
    margin-top: 4px;
    padding: 1px 6px;
    font-size: 12px;
    background: var(--c-sel);
    border: 1px solid var(--c-line);
    border-radius: 2px;
  }
  .tag.local {
    background: var(--c-ok-bg);
    border-color: var(--c-ok-line);
    color: var(--c-ok-text);
  }
  .places,
  .caps {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 10px;
  }
  .place {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    background: var(--c-hidden-bg);
    border: 1px solid var(--c-line);
    border-radius: 2px;
    min-width: 0;
  }
  .path {
    overflow-wrap: anywhere;
    color: var(--c-text);
  }
  dl {
    margin: 0;
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 4px 10px;
  }
  dt {
    color: var(--c-text);
  }
  dd {
    margin: 0;
    color: var(--c-soft);
    font-size: 12px;
  }
  .code,
  .licence-text {
    margin: 0;
    padding: 10px 12px;
    background: var(--c-field);
    border: 1px solid var(--c-line);
    border-radius: 2px;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--c-soft);
  }
  .licence-text {
    max-height: 260px;
    overflow: auto;
  }
  .perms {
    margin: 0;
    padding-left: 18px;
    color: var(--c-soft);
  }
  .chips {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    padding: 3px 8px;
    font-size: 12px;
    background: var(--c-field);
    color: var(--c-soft);
    border: 1px solid var(--c-btn-line);
    border-radius: 2px;
  }
  .chip[aria-pressed="true"] {
    background: var(--c-sel);
    border-color: var(--c-accent-line);
    color: var(--c-text);
  }
  .count {
    color: var(--c-muted);
    font-weight: 400;
  }
  .search {
    box-sizing: border-box;
    width: min(420px, 100%);
    height: 32px;
    padding: 0 10px;
    background: var(--c-field);
    color: var(--c-text);
    border: 1px solid var(--c-btn-line);
    border-radius: 2px;
    font: inherit;
  }
  .libs-head {
    margin-top: 8px;
  }
  .libs {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .libs li {
    border-top: 1px solid var(--c-line);
  }
  .lib-row {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(70px, 0.6fr) minmax(0, 2fr) auto;
    gap: 10px;
    align-items: baseline;
    padding: 5px 0;
    font-size: 12px;
  }
  .lib-name {
    color: var(--c-text);
    overflow-wrap: anywhere;
  }
  .lib-version {
    color: var(--c-muted);
    font-variant-numeric: tabular-nums;
  }
  .lib-licence {
    color: var(--c-soft);
    overflow-wrap: anywhere;
  }
  .lib-detail {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 0 0 10px;
  }
  @media (max-width: 640px) {
    .intro {
      flex-direction: column;
    }
    .lib-row {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .lib-version,
    .lib-licence {
      grid-column: 1;
    }
  }
</style>
