// The phone's connection to Companion on the Mac (src-tauri/src/phone.rs): the same data
// as the windows get, and a short list of actions. The page itself holds nothing secret.
// The key comes from the QR code and is never sent; everything is encrypted with it (seal.ts).
import { i18n } from "../i18n/i18n.svelte";
import { en } from "../i18n/locales/en";
import { live } from "../live.svelte";
import { normalizeSettings } from "../settings";
import { settings } from "../settings.svelte";
import { onApple } from "./apple";
import { errorKey, keyFrom, parseDirector, parseSaved, type Act, type Answer, type DirectorState, type Saved } from "./link";
import { hello, Messages, RANDOM, Session } from "./seal";

const STORAGE_KEY = "companion.phone";
/** Companion sends something at least every 6 seconds; longer silence means it is gone. */
const SILENCE_MS = 15_000;
const RETRY_MS = 2_000;
const NOTE_MS = 5_000;
/** A button pressed while the connection comes back waits this long for it. */
const READY_MS = 5_000;
/** A button has to arrive within this time; doing it may take longer. */
const ARRIVE_MS = 10_000;

const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));

const post = (path: string, body: Uint8Array<ArrayBuffer>, signal: AbortSignal) =>
  fetch(path, { method: "POST", headers: { "Content-Type": "application/octet-stream" }, body, signal });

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
  #session: Session | null = null;
  /** The buttons before this one have arrived. */
  #sent: Promise<unknown> = Promise.resolve();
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
      this.state = "connecting";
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
    this.#session = null;
    this.#stop = new AbortController();
    void this.#keep(this.#stop.signal);
  }

  async #keep(stopped: AbortSignal) {
    while (!stopped.aborted) {
      if (!this.saved.key) {
        this.state = "unpaired";
        return;
      }
      // Refused before: keep saying so until it works.
      if (this.state !== "unpaired") this.state = "connecting";
      try {
        if (await this.#listen(stopped)) {
          this.state = "unpaired";
          return;
        }
      } catch {
        /* gone; try again below */
      }
      if (stopped.aborted) return;
      if (this.state !== "unpaired") this.state = "connecting";
      await sleep(RETRY_MS);
    }
  }

  /**
   * Until the connection is gone. Gives true when Companion does not know our key. That answer
   * is not proven, so we keep the key: otherwise anyone on the network could unpair this phone.
   */
  async #listen(stopped: AbortSignal): Promise<boolean> {
    const silent = new AbortController();
    let timer = setTimeout(() => silent.abort(), SILENCE_MS);
    let session: Session | null = null;
    try {
      // Not AbortSignal.any: iPhones before iOS 17.4 do not have it.
      stopped.addEventListener("abort", () => silent.abort(), { signal: silent.signal });
      const { key } = this.saved;
      const random = crypto.getRandomValues(new Uint8Array(RANDOM));
      const greeting = await post("/api/hello", hello(key, random), silent.signal);
      if (greeting.status === 401) return true;
      if (!greeting.ok) return false;
      session = new Session(key, random, new Uint8Array(await greeting.arrayBuffer()));
      const response = await post("/api/events", session.open(), silent.signal);
      if (!response.ok || !response.body) return false;
      const reader = response.body.getReader();
      const messages = new Messages();
      for (;;) {
        const { done, value } = await reader.read();
        if (done || stopped.aborted) return false;
        for (const sealed of messages.push(value)) {
          for (const { event, payload } of session.news(sealed)) this.#receive(event, payload);
          clearTimeout(timer);
          timer = setTimeout(() => silent.abort(), SILENCE_MS);
          this.#session = session;
          this.state = "connected";
          this.seen = true;
        }
      }
    } finally {
      clearTimeout(timer);
      silent.abort();
      if (this.#session === session) this.#session = null;
    }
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

  async #press(act: Act): Promise<Answer> {
    // One by one until each has arrived, because Companion refuses one that is older than the
    // last. Not until it is done: pressing "skip the red flag" again stops the search.
    const sent = this.#sent.then(() => this.#send(act));
    this.#sent = sent.catch(() => {});
    const { session, number, response } = await sent;
    return session.answer(number, new Uint8Array(await response.arrayBuffer())) as Answer;
  }

  async #send(act: Act) {
    for (let waited = 0; !this.#session && waited < READY_MS; waited += 100) await sleep(100);
    const session = this.#session;
    if (!session) throw new Error("no connection");
    const { number, body } = session.press(act);
    const late = new AbortController();
    const timer = setTimeout(() => late.abort(), ARRIVE_MS);
    try {
      const response = await post("/api/do", body, late.signal);
      if (!response.ok) throw new Error("refused");
      return { session, number, response };
    } finally {
      clearTimeout(timer);
    }
  }

  /** Sends an action; gives true when it worked. What went wrong is shown above the buttons. */
  async act(act: Act): Promise<boolean> {
    this.busy = act.do;
    let answer: Answer;
    try {
      answer = await this.#press(act);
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
