<script lang="ts">
  import { onMount } from "svelte";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live } from "$lib/live.svelte";
  import { messageTone } from "$lib/tone";
  import "$lib/overlay.css";

  onMount(() => live.start());

  const connected = $derived(live.connection?.kind === "connected");
  const message = $derived(connected ? live.raceControl : null);
  const tone = $derived(message ? messageTone(message) : "neutral");
  const stale = $derived(message !== null && !live.raceControlFresh);

  const title = $derived.by(() => {
    if (connected) return message ? message.message : i18n.t("raceControl.empty");
    if (live.connection?.kind === "waitingForSession") return i18n.t("status.noSession");
    if (live.connection?.kind === "disconnected") return i18n.t("status.waiting");
    return i18n.t("status.connecting");
  });
  const detail = $derived.by(() => {
    if (connected) {
      return message && message.lap !== null
        ? i18n.t("raceControl.lap", { lap: message.lap })
        : "";
    }
    if (live.connection?.kind === "waitingForSession") return i18n.t("status.noSessionHint");
    if (live.connection?.kind === "disconnected") {
      return i18n.t("status.waitingDetail", { reason: live.connection.reason });
    }
    return "";
  });
</script>

<main class="card tone-{tone}" class:stale data-tauri-drag-region>
  <div class="title message">{title}</div>
  <div class="detail">{detail}</div>
</main>

<style>
  /* Race control messages can be long: allow two lines. */
  .card .title.message {
    font-size: 20px;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
</style>
