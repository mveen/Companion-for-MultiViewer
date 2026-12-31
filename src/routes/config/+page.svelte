<script lang="ts">
  // The configuration window. This page switches between the views and listens to the
  // app menu; the parts themselves are in src/lib/config.
  import "../../lib/theme.css";
  import "@fontsource/lexend/400.css";
  import "@fontsource/lexend/500.css";
  import "@fontsource/lexend/600.css";
  import "../../lib/config/config.css";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount, tick } from "svelte";
  import About from "../../lib/About.svelte";
  import { backup } from "../../lib/config/backup.svelte";
  import ConfigFooter from "../../lib/config/ConfigFooter.svelte";
  import ConfigHeader from "../../lib/config/ConfigHeader.svelte";
  import { core } from "../../lib/config/core.svelte";
  import DirectorHelp from "../../lib/DirectorHelp.svelte";
  import ImportDialog from "../../lib/config/ImportDialog.svelte";
  import { multiviewer } from "../../lib/config/multiviewer.svelte";
  import { setups } from "../../lib/config/setups.svelte";
  import SetupsPanel from "../../lib/config/SetupsPanel.svelte";
  import { shortcutStatus } from "../../lib/config/shortcutStatus.svelte";
  import StatusBar from "../../lib/config/StatusBar.svelte";
  import SyncPanel from "../../lib/config/SyncPanel.svelte";
  import { lights } from "../../lib/config/lights.svelte";
  import { phone } from "../../lib/config/phone.svelte";
  import Sidebar from "../../lib/config/Sidebar.svelte";
  import TextPage from "../../lib/config/TextPage.svelte";
  import { isGeneral, type SettingsPage, type View } from "../../lib/config/view";
  import WindowDetails from "../../lib/config/WindowDetails.svelte";
  import WindowsBar from "../../lib/config/WindowsBar.svelte";
  import { readSessionType, type WindowFilter } from "../../lib/configView";
  import LightsView from "../../lib/LightsView.svelte";
  import PhoneView from "../../lib/PhoneView.svelte";
  import { listenAll } from "../../lib/events";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import { menuTexts } from "../../lib/menuTexts";
  import PitLossCircuits from "../../lib/PitLossCircuits.svelte";
  import { settings } from "../../lib/settings.svelte";
  import Shortcuts from "../../lib/Shortcuts.svelte";
  import UpdateBar from "../../lib/UpdateBar.svelte";
  import { updater } from "../../lib/updater.svelte";

  let view = $state<View>("settings");
  let page = $state<SettingsPage>("racecontrol");
  /** A narrow window shows the list or the page, never both. */
  let pageOpen = $state(false);
  /** Follows the session until you choose one yourself. */
  let chosenFilter = $state<WindowFilter>();
  const sessionKind = $derived(live.connection?.kind === "connected" ? readSessionType(live.sessionType)?.kind : undefined);
  const filter = $derived<WindowFilter>(chosenFilter ?? sessionKind ?? "all");

  // Here and not in their own parts: these also go on while another view is open.
  $effect(() => shortcutStatus.register());
  $effect(() => multiviewer.startAutomatically());
  $effect(() => setups.openAutomatically());
  $effect(() => setups.arrangeWhenOpen());
  // The lights follow their settings, whichever view or window is open.
  $effect(() => lights.send());
  // The menu bar is made by the app itself: give it its texts, again when the language changes.
  $effect(() => void invoke("set_menu_texts", { texts: menuTexts(i18n.t) }).catch(() => {}));

  /** The button that opened another view: coming back, the keyboard goes on from there. */
  let openedFrom = "";

  function showView(next: View) {
    if (view === "settings") openedFrom = document.activeElement?.id ?? "";
    view = next;
    window.scrollTo({ top: 0 });
    if (next === "settings" && openedFrom) void focus(`#${openedFrom}`);
  }

  /** After the page has changed; without this the keyboard would start at the top again. */
  async function focus(selector: string) {
    await tick();
    document.querySelector<HTMLElement>(selector)?.focus({ preventScroll: true });
  }

  const narrow = () => window.matchMedia("(max-width: 760px)").matches;

  function select(next: SettingsPage) {
    page = next;
    pageOpen = true;
    // The new page starts at its top, also when you scrolled down the list for it.
    if (!narrow()) return;
    window.scrollTo({ top: 0 });
    void focus(".to-list");
  }

  function toList() {
    pageOpen = false;
    void focus(isGeneral(page) ? `#page-${page}` : `#tile-${page} .pick`);
  }

  const driverSwitchTitle = $derived(settings.value.drivers.some((n) => n) ? "" : i18n.t("config.driver.pickFirst"));

  /** Without any driver the switch shows the driver settings, where you choose one. */
  async function toggleDrivers() {
    if (!(await core.toggleDrivers())) select("driver");
  }

  onMount(() => {
    const stopLive = live.start();
    const stopSettings = settings.start();
    const stopLights = lights.start();
    const stopPhone = phone.start();
    void core.refresh();
    const refresh = () => void core.refresh();
    const stopEvents = listenAll({
      // From the app menu.
      "show-about": () => showView("about"),
      "show-shortcuts": () => showView("shortcuts"),
      // Always, also when the check at startup is off.
      "check-updates": () => void updater.look(true),
      "export-settings": () => void backup.export(),
      "import-settings": () => {
        showView("settings");
        void backup.import();
      },
      shortcut: (event) => shortcutStatus.show(event),
      // A window that was opened, closed, locked or changed without this window being involved.
      "overlay-visibility": refresh,
      "placing-changed": refresh,
      "on-top-changed": refresh,
      "setups-changed": refresh,
    });
    // At startup: only a found update shows up; installing waits for the user.
    if (settings.value.checkUpdates) void updater.look(false);
    // After a reload overlays may already be open: give them the saved settings and language.
    settings.broadcast();
    return () => {
      stopEvents();
      stopLive();
      stopSettings();
      stopLights();
      stopPhone();
    };
  });
</script>

<main>
  <ConfigHeader />
  <UpdateBar />

  {#if view === "pitLoss"}
    <PitLossCircuits onback={() => showView("settings")} />
  {:else if view === "director"}
    <DirectorHelp onback={() => showView("settings")} />
  {:else if view === "about"}
    <About onback={() => showView("settings")} />
  {:else if view === "shortcuts"}
    <Shortcuts
      onback={() => showView("settings")}
      registration={shortcutStatus.registration}
      last={shortcutStatus.last}
      onrecording={(on) => (shortcutStatus.recording = on)}
    />
  {:else}
    <div class="cfg settings">
      <StatusBar />
      {#if core.error}<p class="error" role="alert">{core.error}</p>{/if}
      <div class="announce" role="status">{#if backup.notice}<p class="notice">✓ {backup.notice}</p>{/if}</div>
      <div class={["layout", { "page-open": pageOpen, general: isGeneral(page) }]}>
        <div class="list"><Sidebar {page} onselect={select} {filter} onfilter={(f) => (chosenFilter = f)} {toggleDrivers} {driverSwitchTitle} /></div>
        <div class="all-windows"><WindowsBar {filter} /></div>
        <div class="page-area">
          <button class="ghost to-list" onclick={toList}>‹ {i18n.t("config.toList")}</button>
          {#if page === "setup"}
            <SetupsPanel />
          {:else if page === "sync"}
            <SyncPanel />
          {:else if page === "text"}
            <TextPage />
          {:else if page === "lights"}
            <LightsView />
          {:else if page === "phone"}
            <PhoneView />
          {:else}
            <WindowDetails name={page} {filter} {toggleDrivers} {driverSwitchTitle} {showView} onshared={() => select("text")} />
          {/if}
        </div>
      </div>

      <ConfigFooter {showView} />
    </div>
  {/if}

  <ImportDialog />
</main>

<style>
  main {
    padding: 18px 22px 18px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  /* Its parts take part in the layout of `main` directly. */
  .settings {
    display: contents;
  }
  /* The list on the left, the chosen page on the right. */
  .layout {
    display: grid;
    grid-template-columns: 320px minmax(0, 1fr);
    grid-template-rows: auto 1fr;
    gap: 16px 18px;
    align-items: start;
  }
  .list {
    grid-row: 1 / -1;
    min-width: 0;
  }
  .page-area {
    position: sticky;
    top: 16px;
    min-width: 0;
  }
  .general .all-windows,
  .to-list {
    display: none;
  }
  .general .page-area {
    grid-row: 1 / -1;
  }
  @media (max-width: 760px) {
    .layout {
      display: flex;
      flex-direction: column;
      align-items: stretch;
    }
    .all-windows,
    .general .all-windows {
      display: block;
      order: -1;
    }
    .page-area {
      position: static;
    }
    .layout:not(.page-open) .page-area,
    .page-open .list,
    .page-open .all-windows {
      display: none;
    }
    .to-list {
      display: block;
      margin-bottom: 12px;
    }
  }
  .error {
    color: var(--c-error);
    font-size: 13px;
  }
  .notice {
    font-size: 13px;
    color: var(--c-soft);
  }
</style>
