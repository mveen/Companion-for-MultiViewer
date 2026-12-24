<script lang="ts">
  // The title bar: logo, name, light or dark, "Always on top" and the language.
  import { LOCALE_NAMES, SUPPORTED_LOCALES } from "../i18n/core";
  import { i18n } from "../i18n/i18n.svelte";
  import { APPEARANCES } from "../settings";
  import { settings } from "../settings.svelte";
  import { core } from "./core.svelte";
  import Flag from "./Flag.svelte";
  import Switch from "./Switch.svelte";

  // Light or dark: "auto" follows macOS, which the web view reports as prefers-color-scheme.
  let systemLight = $state(false);
  const theme = $derived(settings.value.appearance === "auto" ? (systemLight ? "light" : "dark") : settings.value.appearance);
  $effect(() => {
    const query = window.matchMedia("(prefers-color-scheme: light)");
    systemLight = query.matches;
    const onChange = (e: MediaQueryListEvent) => (systemLight = e.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  });
  $effect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.style.colorScheme = theme;
  });
</script>

<header class="cfg">
  <img class="logo" src="/app-icon.png" alt="" width="44" height="44" />
  <h1>{i18n.t("config.title")}</h1>
  <div class="segmented icons" role="group" aria-label={i18n.t("config.appearance")}>
    {#each APPEARANCES as a (a)}
      {const name = $derived(i18n.t(`config.appearance.${a}`))}
      <button
        aria-pressed={settings.value.appearance === a}
        aria-label={i18n.t("config.appearance.pick", { name })}
        title={a === "auto" ? `${name}: ${i18n.t("config.appearance.autoHint")}` : name}
        onclick={() => settings.update({ appearance: a })}
      >
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          {#if a === "auto"}
            <path d="M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z" /><path d="M12 3a9 9 0 0 1 0 18z" fill="currentColor" stroke="none" />
          {:else if a === "dark"}
            <path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z" />
          {:else}
            <path d="M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
          {/if}
        </svg>
      </button>
    {/each}
  </div>
  <label
    class="on-top"
    title={core.onTop.config === false ? i18n.t("config.notOnTop") : i18n.t("menu.alwaysOnTop")}
  >
    <span id="on-top">{i18n.t("menu.alwaysOnTop")}</span>
    <Switch on={core.onTop.config !== false} labelledby="on-top" onclick={() => void core.setOnTop(core.onTop.config === false)} />
  </label>
  <label class="language" title={i18n.t("config.language")}>
    <Flag locale={i18n.locale} />
    <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
    <!-- The real list of languages, invisible on top of the flag: the menu is the system's own. -->
    <select aria-label={i18n.t("config.languageNow", { name: LOCALE_NAMES[i18n.locale] })} value={i18n.locale} onchange={(e) => settings.setLocale(e.currentTarget.value)}>
      {#each SUPPORTED_LOCALES as locale (locale)}
        <option value={locale}>{LOCALE_NAMES[locale]}</option>
      {/each}
    </select>
  </label>
</header>

<style>
  h1 {
    flex: 1 1 auto;
    min-width: 0;
    font-size: 18px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 44px;
  }
  .logo {
    display: block;
    flex: none;
    margin: -4px;
  }
  .language {
    position: relative;
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    padding: 0 8px 0 10px;
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    background: var(--c-card);
    color: var(--c-soft);
    cursor: pointer;
  }
  /* "Always on top" for this window itself, as a switch next to the appearance and the language. */
  .on-top {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 6px 0 12px;
    border: 1px solid var(--c-btn-line);
    border-radius: 6px;
    background: var(--c-card);
    color: var(--c-soft);
    cursor: pointer;
  }
  .on-top :global(.switch) {
    width: 40px;
    height: 24px;
    border-radius: 12px;
  }
  .on-top :global(.switch .knob) {
    width: 16px;
    height: 16px;
  }
  .on-top :global(.switch.on .knob) {
    left: 20px;
  }
  .language :global(svg) {
    display: block;
  }
  .language select {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    min-width: 0;
    opacity: 0;
    cursor: pointer;
  }
  @media (max-width: 640px) {
    header {
      flex-wrap: wrap;
    }
    h1 {
      flex-basis: 0;
    }
    .on-top {
      order: 1;
      flex: 1 0 100%;
      box-sizing: border-box;
      justify-content: space-between;
    }
  }
  @media (max-width: 760px) {
    h1 {
      font-size: 15px;
    }
  }
  @media (max-width: 480px) {
    h1 {
      font-size: 13px;
    }
  }
</style>
