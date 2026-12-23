// Keeps the screen of the phone on. Without https a browser does not offer its own way to do
// that; a tiny silent film does the same. It may only start after a touch.
import NoSleep from "nosleep.js";
import { onApple } from "./apple";

const visible = () => document.visibilityState === "visible";

export class Awake {
  #noSleep: NoSleep | undefined;
  #wanted = false;
  #busy = false;

  /** Call this at every touch: it does nothing while the film plays. */
  async on() {
    this.#wanted = true;
    if (this.#busy || (this.#noSleep?.isEnabled && !this.#film?.paused)) return;
    this.#busy = true;
    try {
      await (this.#noSleep ??= this.#make()).enable();
      // Switched off while it was starting.
      if (!this.#wanted) this.off();
    } catch {
      /* not allowed yet: the next touch tries again */
    } finally {
      this.#busy = false;
    }
  }

  off() {
    this.#wanted = false;
    this.#noSleep?.disable();
  }

  /** The library's own film; there is none where the browser has a real wake lock. */
  get #film() {
    return (this.#noSleep as { noSleepVideo?: HTMLVideoElement } | undefined)?.noSleepVideo;
  }

  #make(): NoSleep {
    const noSleep = new NoSleep();
    this.#noSleep = noSleep;
    const film = this.#film;
    if (!film) return noSleep;
    // An iPhone does not stay on for a film that loops, and the WebM one can. The other
    // film jumps back by itself.
    if (onApple()) film.querySelector('source[type="video/webm"]')?.remove();
    // The film can reach its end, or the phone stops it: for a call, or while you look elsewhere.
    const again = () => {
      if (this.#wanted && visible()) film.play().catch(() => {});
    };
    film.addEventListener("ended", again);
    film.addEventListener("pause", () => !film.ended && setTimeout(again, 500));
    document.addEventListener("visibilitychange", () => film.paused && again());
    return noSleep;
  }
}
