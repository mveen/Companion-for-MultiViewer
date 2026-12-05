// The right-click menu of every window (Reload, Always on top). The core builds
// and handles it; the page only asks for it, with texts in the chosen language.

/** Text fields keep their own menu (cut, copy, paste). */
export function keepsOwnMenu(target: unknown): boolean {
  if (typeof target !== "object" || target === null) return false;
  const t = target as { tagName?: unknown; type?: unknown; isContentEditable?: unknown };
  if (t.isContentEditable === true || t.tagName === "TEXTAREA") return true;
  return t.tagName === "INPUT" && t.type !== "checkbox" && t.type !== "radio";
}

type MenuEvent = { target: unknown; preventDefault(): void };
type Host = {
  addEventListener(type: "contextmenu", listener: (e: MenuEvent) => void, options: { capture: boolean }): void;
  removeEventListener(type: "contextmenu", listener: (e: MenuEvent) => void, options: { capture: boolean }): void;
};

/** Replaces the web view's own menu with `show`. Returns a function that undoes this. */
export function installWindowMenu(host: Host, show: () => Promise<unknown>): () => void {
  const onMenu = (event: MenuEvent) => {
    if (keepsOwnMenu(event.target)) return;
    event.preventDefault();
    void show().catch((e) => console.error("could not show the window menu", e));
  };
  // Capture phase: the radar map handles this event itself and must not swallow it.
  host.addEventListener("contextmenu", onMenu, { capture: true });
  return () => host.removeEventListener("contextmenu", onMenu, { capture: true });
}
