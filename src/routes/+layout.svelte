<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { i18n } from "../lib/i18n/i18n.svelte";
  import { installWindowMenu } from "../lib/windowMenu";

  let { children } = $props();

  // Every window: right-click for Reload and Always on top.
  onMount(() =>
    installWindowMenu(window, () =>
      invoke("show_window_menu", {
        reloadText: i18n.t("menu.reload"),
        onTopText: i18n.t("menu.alwaysOnTop"),
      }),
    ),
  );
</script>

{@render children()}
