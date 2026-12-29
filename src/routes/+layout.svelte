<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { page } from "$app/state";
  import { onMount } from "svelte";
  import { i18n } from "../lib/i18n/i18n.svelte";
  import { ownFonts } from "../lib/ownFonts.svelte";
  import { currentDriverMenu, installWindowMenu } from "../lib/windowMenu";

  let { children } = $props();

  // Every window: right-click for Reload and Always on top; "my driver" windows also get Switch driver.
  // And every window shows the fonts the user chose.
  onMount(() => {
    // On the phone this page runs in a normal browser, without the app around it.
    if (page.url.pathname === "/phone") return;
    const stopFonts = ownFonts.start();
    const stopMenu = installWindowMenu(window, () =>
      invoke("show_window_menu", {
        reloadText: i18n.t("menu.reload"),
        onTopText: i18n.t("menu.alwaysOnTop"),
        drivers: currentDriverMenu(),
      }),
    );
    return () => {
      stopFonts();
      stopMenu();
    };
  });
</script>

{@render children()}
