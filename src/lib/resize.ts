// A resize handle for windows without a frame. Native edge-resizing is not
// available on every system for frameless windows, so we do it ourselves.
import { invoke } from "@tauri-apps/api/core";
import type { Attachment } from "svelte/attachments";

export type Size = { width: number; height: number };

export type Bounds = { x: number; y: number; width: number; height: number };
/** Which sides move: n = top, s = bottom, e = right, w = left (e.g. "se" is a corner). */
export type Edge = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";

/**
 * New window bounds after dragging an edge or corner by (dx, dy). The opposite
 * side stays where it is, and the window never gets smaller than `min`. Pure.
 */
export function nextBounds(start: Bounds, dx: number, dy: number, edge: Edge, min: Size): Bounds {
  let { x, y, width, height } = start;
  if (edge.includes("e")) width = start.width + dx;
  if (edge.includes("s")) height = start.height + dy;
  if (edge.includes("w")) {
    width = start.width - dx;
    if (width < min.width) width = min.width;
    x = start.x + start.width - width;
  }
  if (edge.includes("n")) {
    height = start.height - dy;
    if (height < min.height) height = min.height;
    y = start.y + start.height - height;
  }
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.max(min.width, Math.round(width)),
    height: Math.max(min.height, Math.round(height)),
  };
}

/**
 * Attachment for an edge or corner element; dragging resizes the window. It takes a function, and only calls
 * it while dragging: an attachment starts again when something it read changes, which would break off the drag.
 */
export function edgeResize(options: () => { edge: Edge; min: Size }): Attachment<HTMLElement> {
  return (node) => {
    let start: { bounds: Bounds; x: number; y: number } | null = null;
    let frame = 0;
    let pending: Bounds | null = null;

    function apply() {
      frame = 0;
      if (!pending) return;
      const b = pending;
      const { min } = options();
      pending = null;
      void invoke("set_window_bounds", {
          x: b.x,
          y: b.y,
          w: b.width,
          h: b.height,
          minW: min.width,
          minH: min.height,
        }).catch(() => {});
    }

    async function down(event: PointerEvent) {
      if (event.button !== 0) return;
      event.preventDefault();
      const id = event.pointerId;
      const from = { x: event.screenX, y: event.screenY };
      node.setPointerCapture(id);
      try {
        const [x, y, width, height] = await invoke<number[]>("window_bounds");
        start = { bounds: { x, y, width, height }, ...from };
      } catch {
        start = null;
      }
    }
    const onDown = (event: PointerEvent) => void down(event);
    function move(event: PointerEvent) {
      if (!start) return;
      const { edge, min } = options();
      pending = nextBounds(start.bounds, event.screenX - start.x, event.screenY - start.y, edge, min);
      if (!frame) frame = requestAnimationFrame(apply);
    }
    function up(event: PointerEvent) {
      start = null;
      if (node.hasPointerCapture(event.pointerId)) node.releasePointerCapture(event.pointerId);
    }

    node.addEventListener("pointerdown", onDown);
    node.addEventListener("pointermove", move);
    node.addEventListener("pointerup", up);
    node.addEventListener("pointercancel", up);
    return () => {
      cancelAnimationFrame(frame);
      node.removeEventListener("pointerdown", onDown);
      node.removeEventListener("pointermove", move);
      node.removeEventListener("pointerup", up);
      node.removeEventListener("pointercancel", up);
    };
  };
}
