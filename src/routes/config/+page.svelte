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
  import { setups } from "../../lib/config/setups.svelte";
  import SetupsPanel from "../../lib/config/SetupsPanel.svelte";
  import { shortcutStatus } from "../../lib/config/shortcutStatus.svelte";
  import StatusBar from "../../lib/config/StatusBar.svelte";
  import SyncPanel from "../../lib/config/SyncPanel.svelte";
  import { lights } from "../../lib/config/lights.svelte";
  import LightsRow from "../../lib/config/LightsRow.svelte";
  import type { View } from "../../lib/config/view";
  import WindowDetails from "../../lib/config/WindowDetails.svelte";
  import WindowList from "../../lib/config/WindowList.svelte";
  import WindowsHeader from "../../lib/config/WindowsHeader.svelte";
  import LightsView from "../../lib/LightsView.svelte";
  import { listenAll } from "../../lib/events";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { live } from "../../lib/live.svelte";
  import { menuTexts } from "../../lib/menuTexts";
  import PitLossCircuits from "../../lib/PitLossCircuits.svelte";
  import { settings } from "../../lib/settings.svelte";
  import Shortcuts from "../../lib/Shortcuts.svelte";
  import UpdateBar from "../../lib/UpdateBar.svelte";
  import { updater } from "../../lib/updater.svelte";
  import type { WindowName } from "../../lib/windows";

  let view = $state<View>("settings");
  /** The window whose settings the panel shows. */
  let selected = $state<WindowName>("racecontrol");
  let detailsEl = $state<HTMLElement>();

  // Here and not in their own parts: these also go on while another view is open.
  $effect(() => shortcutStatus.register());
  $effect(() => setups.openAutomatically());
  // The lights follow their settings, whichever view or window is open.
  $effect(() => lights.send());
  // The menu bar is made by the app itself: give it its texts, again when the language changes.
  $effect(() => void invoke("set_menu_texts", { texts: menuTexts(i18n.t) }).catch(() => {}));

  function showView(next: View) {
    view = next;
    window.scrollTo({ top: 0 });
  }

  /** In a narrow window the panel sits right below the chosen row: bring it into view. */
  async function select(name: WindowName) {
    selected = name;
    await tick();
    if (window.matchMedia("(max-width: 760px)").matches) detailsEl?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }

  const driverSwitchTitle = $derived(settings.value.drivers.some((n) => n) ? "" : i18n.t("config.driver.pickFirst"));

  /** Without any driver the switch shows the driver settings, where you choose one. */
  async function toggleDrivers() {
    if (!(await core.toggleDrivers())) await select("driver");
  }

  onMount(() => {
    const stopLive = live.start();
    const stopSettings = settings.start();
    const stopLights = lights.start();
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
    // Overlay windows load at startup: give them the saved settings and language.
    settings.broadcast();
    return () => {
      stopEvents();
      stopLive();
      stopSettings();
      stopLights();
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
  {:else if view === "lights"}
    <LightsView onback={() => showView("settings")} />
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
      <div class="top">
        <SetupsPanel />
        <SyncPanel />
      </div>
      <WindowsHeader />
      <div class="layout">
        <WindowList {selected} onselect={select} {toggleDrivers} {driverSwitchTitle}>
          <LightsRow {showView} />
        </WindowList>
        <WindowDetails tile={selected} {toggleDrivers} {driverSwitchTitle} {showView} bind:element={detailsEl} />
      </div>

      {#if core.error}<p class="error" role="alert">{core.error}</p>{/if}
      {#if backup.notice}<p class="notice" role="status">✓ {backup.notice}</p>{/if}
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
  .top {
    display: grid;
    grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
    gap: 14px;
    align-items: stretch;
  }
  /* Rows on the left, the settings of the chosen one on the right. */
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(320px, 400px);
    gap: 16px;
    align-items: start;
  }
  @media (max-width: 760px) {
    .top {
      display: contents;
    }
    /* One column: the settings right below the chosen row. */
    .layout {
      order: 4;
      grid-template-columns: minmax(0, 1fr);
      gap: 12px;
    }
  }
  @media (max-width: 760px) {
    .error {
      order: 6;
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
