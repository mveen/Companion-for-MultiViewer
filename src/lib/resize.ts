// A resize handle for windows without a frame. Native edge-resizing is not
// available on every system for frameless windows, so we do it ourselves.
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";

export type Size = { width: number; height: number };

/** New window size after dragging by (dx, dy), never smaller than `min`. Pure. */
export function nextSize(start: Size, dx: number, dy: number, min: Size): Size {
  return {
    width: Math.max(min.width, Math.round(start.width + dx)),
    height: Math.max(min.height, Math.round(start.height + dy)),
  };
}

/** Svelte action: put it on a small element in the bottom-right corner. */
export function resizeGrip(node: HTMLElement, min: Size = { width: 120, height: 24 }) {
  let start: { size: Size; x: number; y: number } | null = null;
  let frame = 0;
  let pending: Size | null = null;

  function apply() {
    frame = 0;
    if (!pending) return;
    const size = pending;
    pending = null;
    void getCurrentWindow()
      .setSize(new LogicalSize(size.width, size.height))
      .catch(() => {});
  }

  function down(event: PointerEvent) {
    if (event.button !== 0) return;
    event.preventDefault();
    node.setPointerCapture(event.pointerId);
    start = {
      size: { width: window.innerWidth, height: window.innerHeight },
      x: event.screenX,
      y: event.screenY,
    };
  }
  function move(event: PointerEvent) {
    if (!start) return;
    pending = nextSize(start.size, event.screenX - start.x, event.screenY - start.y, min);
    if (!frame) frame = requestAnimationFrame(apply);
  }
  function up(event: PointerEvent) {
    start = null;
    if (node.hasPointerCapture(event.pointerId)) node.releasePointerCapture(event.pointerId);
  }

  node.addEventListener("pointerdown", down);
  node.addEventListener("pointermove", move);
  node.addEventListener("pointerup", up);
  node.addEventListener("pointercancel", up);
  return {
    update(next: Size) {
      min = next;
    },
    destroy() {
      cancelAnimationFrame(frame);
      node.removeEventListener("pointerdown", down);
      node.removeEventListener("pointermove", move);
      node.removeEventListener("pointerup", up);
      node.removeEventListener("pointercancel", up);
    },
  };
}
