<script lang="ts">
  // Says that the sector overview is too small for the circuit, with a button that fixes it.
  import { invoke } from "@tauri-apps/api/core";
  import { emit } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { listenAll } from "../events";
  import { i18n } from "../i18n/i18n.svelte";
  import { MAP_WINDOW } from "../trackMap";
  import { core } from "./core.svelte";

  let tooSmall = $state(false);

  onMount(() => {
    const stop = listenAll({ "sectors-room": (payload) => (tooSmall = (payload as { tooSmall: boolean }).tooSmall) });
    // The window tells it on every change; ask how it is now.
    void emit("sectors-room-ask").catch(() => {});
    return stop;
  });

  /** Ends in placing mode: you see what changed, can still move it, and Done keeps it. */
  function enlarge() {
    void core.run(async () => {
      await invoke("grow_window", { label: "sectors", w: MAP_WINDOW.width, h: MAP_WINDOW.height });
      await invoke("set_placing", { label: "sectors", placing: true });
    });
  }
</script>

{#if tooSmall && core.visible.sectors}
  <div class="room" role="status">
    <p>{i18n.t("config.sectorsRoom")}</p>
    <button class="ghost" onclick={enlarge}>{i18n.t("config.sectorsRoom.enlarge")}</button>
  </div>
{/if}

<style>
  .room {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px 12px;
    margin: 8px 0;
    padding: 10px 12px;
    border-radius: 6px;
    font-size: 13px;
    color: var(--c-warn-text);
    background: var(--c-warn-bg);
  }
  .room p {
    flex: 1 1 180px;
  }
</style>
