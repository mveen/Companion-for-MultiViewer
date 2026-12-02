<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { i18n } from "$lib/i18n/i18n.svelte";
  import { bigEnough, clampPoint, regionFrom, type Point, type Region } from "$lib/region";
  import "$lib/overlay.css";

  // This page covers a whole screen. You drag a rectangle; on release the crash
  // window gets that position and size (the Rust core does the placing).
  const TARGET = "crash";

  let start = $state<Point | null>(null);
  let region = $state<Region | null>(null);
  let busy = false;

  const ok = $derived(region !== null && bigEnough(region));

  function point(event: PointerEvent): Point {
    return clampPoint({ x: event.clientX, y: event.clientY }, window.innerWidth, window.innerHeight);
  }

  function down(event: PointerEvent) {
    if (event.button !== 0 || busy) return;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    start = point(event);
    region = regionFrom(start, start);
  }

  function move(event: PointerEvent) {
    if (start) region = regionFrom(start, point(event));
  }

  async function up(event: PointerEvent) {
    if (!start) return;
    const finished = regionFrom(start, point(event));
    start = null;
    if (!bigEnough(finished)) {
      // Too small (or just a click): keep the layer open and let them try again.
      region = finished.w + finished.h < 6 ? null : finished;
      return;
    }
    busy = true;
    try {
      await invoke("finish_region_select", { label: TARGET, ...finished });
    } catch {
      busy = false;
      region = null;
    }
  }

  function cancel() {
    void invoke("cancel_region_select");
  }

  onMount(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") cancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
</script>

<main
  class="pick"
  class:drawing={region !== null}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  oncontextmenu={(e) => {
    e.preventDefault();
    cancel();
  }}
>
  {#if region === null}
    <div class="hint">
      <strong>{i18n.t("picker.hint")}</strong>
      <span>{i18n.t("picker.hintSub")}</span>
    </div>
  {:else}
    <div
      class="box"
      class:small={!ok}
      style="left: {region.x}px; top: {region.y}px; width: {region.w}px; height: {region.h}px"
    >
      <span class="size">
        {Math.round(region.w)} × {Math.round(region.h)}{ok ? "" : ` · ${i18n.t("picker.tooSmall")}`}
      </span>
    </div>
  {/if}
  <button class="cancel" onpointerdown={(e) => e.stopPropagation()} onclick={cancel}>
    {i18n.t("picker.cancel")}
  </button>
</main>

<style>
  .pick {
    position: fixed;
    inset: 0;
    overflow: hidden;
    cursor: crosshair;
    background: rgba(0, 0, 0, 0.32);
    color: #fff;
  }
  /* While dragging, the area outside the rectangle stays dim and the inside is clear. */
  .pick.drawing {
    background: transparent;
  }
  .hint {
    position: absolute;
    left: 50%;
    top: 40%;
    transform: translate(-50%, -50%);
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: center;
    padding: 16px 26px;
    border-radius: 12px;
    background: rgba(20, 20, 24, 0.9);
    text-align: center;
    pointer-events: none;
  }
  .hint strong {
    font-size: 20px;
  }
  .hint span {
    font-size: 13px;
    opacity: 0.8;
  }
  .box {
    position: absolute;
    box-sizing: border-box;
    border: 2px dashed #fff;
    box-shadow: 0 0 0 100vmax rgba(0, 0, 0, 0.4);
    pointer-events: none;
  }
  .box.small {
    border-color: #ff8a8a;
  }
  .size {
    position: absolute;
    left: 0;
    top: -26px;
    padding: 2px 8px;
    border-radius: 6px;
    background: rgba(20, 20, 24, 0.92);
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
  }
  .cancel {
    position: absolute;
    top: 14px;
    right: 14px;
    cursor: pointer;
    font: inherit;
    font-size: 13px;
    padding: 6px 14px;
    border-radius: 8px;
    border: 1px solid rgba(255, 255, 255, 0.5);
    background: rgba(20, 20, 24, 0.9);
    color: #fff;
  }
</style>
