<script lang="ts">
  import { onMount } from "svelte";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { live } from "$lib/live.svelte";
  import { createPlacing } from "$lib/placing.svelte";
  import PlacementFrame from "$lib/PlacementFrame.svelte";
  import { trackTone } from "$lib/tone";
  import "$lib/overlay.css";

  const place = createPlacing("main");
  const MIN = { width: 200, height: 60 };

  onMount(() => {
    const stopPlacing = place.start();
    const stopLive = live.start();
    return () => {
      stopPlacing();
      stopLive();
    };
  });

  const connected = $derived(live.connection?.kind === "connected" && !!live.snapshot);
  const tone = $derived(
    connected && live.snapshot ? trackTone(live.snapshot.track) : "neutral",
  );
  const title = $derived.by(() => {
    if (connected && live.snapshot) return i18n.t(`track.${live.snapshot.track}`);
    if (live.connection?.kind === "waitingForSession") return i18n.t("status.noSession");
    if (live.connection?.kind === "disconnected") return i18n.t("status.waiting");
    return i18n.t("status.connecting");
  });
  const detail = $derived.by(() => {
    if (connected && live.snapshot) return i18n.tOr("session", live.snapshot.session);
    if (live.connection?.kind === "waitingForSession") return i18n.t("status.noSessionHint");
    if (live.connection?.kind === "disconnected") {
      return i18n.t("status.waitingDetail", { reason: live.connection.reason });
    }
    return "";
  });
</script>

<main class="card tone-{tone}" data-tauri-drag-region>
  <div class="title">{title}</div>
  <div class="detail">{detail}</div>
  {#if place.placing}
    <PlacementFrame name={i18n.t("window.main")} min={MIN} onfinish={place.finish} />
  {/if}
</main>
