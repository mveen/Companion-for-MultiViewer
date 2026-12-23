// The phone's connection to Companion on the Mac (src-tauri/src/phone.rs): the same data
// as the windows get, and a short list of actions. The page itself holds nothing secret;
// the key comes from the QR code and goes along in a header with every request.
import { i18n } from "../i18n/i18n.svelte";
import { en } from "../i18n/locales/en";
import { live } from "../live.svelte";
import { normalizeSettings } from "../settings";
import { settings } from "../settings.svelte";
import { onApple } from "./apple";
import { errorKey, keyFrom, Lines, parseDirector, parseSaved, type Act, type Answer, type DirectorState, type Saved } from "./link";

const STORAGE_KEY = "companion.phone";
/** Companion sends something at least every 6 seconds; longer silence means it is gone. */
const SILENCE_MS = 15_000;
const RETRY_MS = 2_000;
const NOTE_MS = 5_000;

function read(): Saved {
  try {
    return parseSaved(localStorage.getItem(STORAGE_KEY));
  } catch {
    return parseSaved(null);
  }
}

class Link {
  state = $state<"unpaired" | "connecting" | "connected">("connecting");
  /** Was there a connection before? Then old data is on screen while it comes back. */
  seen = $state(false);
  director = $state.raw<DirectorState | null>(null);
  directorOpen = $state(false);
  saved = $state<Saved>(read());
  /** The result of the last button, for a few seconds. */
  note = $state<{ text: string; bad: boolean } | null>(null);
  busy = $state<Act["do"] | "">("");
  #stop: AbortController | null = null;
  #noteTimer: ReturnType<typeof setTimeout> | undefined;

  save(patch: Partial<Saved>) {
    this.saved = { ...this.saved, ...patch };
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(this.saved));
    } catch {
      /* storage unavailable: it lasts until the page closes */
    }
  }

  /** Reads the key, connects, and stays connected while the page is in view. */
  start(): () => void {
    const pair = () => {
      const key = keyFrom(location.hash);
      if (!key) return;
      this.save({ key });
      this.#address();
      this.#connect();
    };
    const look = () => {
      if (document.visibilityState === "visible") this.#connect();
      else this.#stop?.abort();
    };
    pair();
    this.#address();
    if (!this.#stop) this.#connect();
    window.addEventListener("hashchange", pair);
    document.addEventListener("visibilitychange", look);
    return () => {
      window.removeEventListener("hashchange", pair);
      document.removeEventListener("visibilitychange", look);
      this.#stop?.abort();
      this.#stop = null;
      clearTimeout(this.#noteTimer);
    };
  }

  /**
   * The key does not stay in the address bar or in a shared link. Except on an iPhone: an icon
   * on its home screen cannot read what Safari remembers, only the address it was made from.
   */
  #address() {
    const hash = onApple() && this.saved.key ? `#${this.saved.key}` : "";
    if (location.hash !== hash) history.replaceState(history.state, "", location.pathname + hash);
  }

  #connect() {
    this.#stop?.abort();
    this.#stop = new AbortController();
    void this.#keep(this.#stop.signal);
  }

  async #keep(stopped: AbortSignal) {
    while (!stopped.aborted) {
      if (!this.saved.key) {
        this.state = "unpaired";
        return;
      }
      this.state = "connecting";
      try {
        await this.#listen(stopped);
      } catch {
        /* gone; try again below */
      }
      if (stopped.aborted) return;
      // Forgotten by Companion: #listen dropped the key, so say so at once.
      if (!this.saved.key) continue;
      this.state = "connecting";
      await new Promise((done) => setTimeout(done, RETRY_MS));
    }
  }

  async #listen(stopped: AbortSignal) {
    const silent = new AbortController();
    let timer = setTimeout(() => silent.abort(), SILENCE_MS);
    try {
      // Not AbortSignal.any: iPhones before iOS 17.4 do not have it.
      stopped.addEventListener("abort", () => silent.abort(), { signal: silent.signal });
      const response = await fetch("/api/events", { headers: this.#headers(), signal: silent.signal });
      if (response.status === 401) {
        this.save({ key: "" });
        return this.#address();
      }
      if (!response.ok || !response.body) return;
      const reader = response.body.getReader();
      const decoder = new TextDecoder();
      const lines = new Lines();
      for (;;) {
        const { done, value } = await reader.read();
        if (done) return;
        clearTimeout(timer);
        timer = setTimeout(() => silent.abort(), SILENCE_MS);
        for (const { event, payload } of lines.push(decoder.decode(value, { stream: true }))) this.#receive(event, payload);
        this.state = "connected";
        this.seen = true;
      }
    } finally {
      clearTimeout(timer);
      silent.abort();
    }
  }

  #headers() {
    return { Authorization: `Bearer ${this.saved.key}` };
  }

  #receive(event: string, payload: unknown) {
    if (event === "settings-changed") settings.value = normalizeSettings(payload);
    else if (event === "locale-changed") i18n.setLocale(String(payload));
    else if (event === "director-state") this.director = parseDirector(payload);
    else if (event === "directorOpen") this.directorOpen = payload === true;
    else live.receive(event, payload);
  }

  say(text: string, bad = false) {
    this.note = { text, bad };
    clearTimeout(this.#noteTimer);
    this.#noteTimer = setTimeout(() => (this.note = null), NOTE_MS);
  }

  /** Sends an action; gives true when it worked. What went wrong is shown above the buttons. */
  async act(act: Act): Promise<boolean> {
    this.busy = act.do;
    let answer: Answer;
    try {
      const response = await fetch("/api/do", {
        method: "POST",
        headers: { ...this.#headers(), "Content-Type": "application/json" },
        body: JSON.stringify(act),
      });
      answer = response.ok ? ((await response.json()) as Answer) : { ok: false, error: "network" };
    } catch {
      answer = { ok: false, error: "network" };
    }
    if (this.busy === act.do) this.busy = "";
    if (!answer.ok) {
      const { key, params } = errorKey(answer.error, en);
      this.say(i18n.t(key, params), true);
    } else {
      this.note = null;
    }
    return answer.ok;
  }
}

export const link = new Link();
