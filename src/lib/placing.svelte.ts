import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isPlacing, placingFromEvent, unlocksOnPress, usesWindow } from "./placing";

declare global {
  interface Window {
    __companionPlacing?: boolean;
  }
}

/**
 * Whether this window is in placing mode. The core tells the page three ways, so
 * the window can never stay invisible: directly by script (`companion-placing`),
 * by event, and by asking on start and whenever the window gets shown or focused.
 */
export function createPlacing(label: string) {
  let placing = $state(false);

  async function ask() {
    try {
      placing = isPlacing(await invoke("placing_state"), label);
    } catch {
      /* the core is not reachable: keep what we know */
    }
  }

  return {
    get placing() {
      return placing;
    },
    /** Call from onMount; returns the cleanup. */
    start(): () => void {
      let alive = true;
      let unlisten: (() => void) | undefined;
      if (window.__companionPlacing === true) placing = true;
      void ask();
      const onScript = (event: Event) => {
        placing = (event as CustomEvent<boolean>).detail === true;
      };
      // A press anywhere on a locked window unlocks it. The window itself is a
      // drag region, so holding the button moves it right away.
      const onPress = (event: PointerEvent) => {
        if (!unlocksOnPress(event.button, placing) || usesWindow(event.target)) return;
        placing = true;
        void invoke("set_placing", { label, placing: true }).catch(ask);
      };
      const onFocus = () => void ask();
      const onVisible = () => {
        if (document.visibilityState === "visible") void ask();
      };
      window.addEventListener("companion-placing", onScript);
      window.addEventListener("focus", onFocus);
      window.addEventListener("pointerdown", onPress);
      document.addEventListener("visibilitychange", onVisible);
      void listen("placing-changed", (e) => {
        const next = placingFromEvent(e.payload, label);
        if (next !== null) placing = next;
      }).then((fn) => {
        if (alive) unlisten = fn;
        else fn();
      });
      return () => {
        alive = false;
        unlisten?.();
        window.removeEventListener("companion-placing", onScript);
        window.removeEventListener("focus", onFocus);
        window.removeEventListener("pointerdown", onPress);
        document.removeEventListener("visibilitychange", onVisible);
      };
    },
    /** Lock the window: the core saves where it is. */
    finish: () => {
      placing = false;
      void invoke("set_placing", { label, placing: false }).catch(() => {});
    },
  };
}
