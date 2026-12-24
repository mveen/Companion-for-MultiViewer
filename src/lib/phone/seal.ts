// The encryption between this page and Companion; src-tauri/src/phone_seal.rs is the other side
// and explains how a session goes. A page over plain HTTP gets no encryption from the browser
// (`crypto.subtle` is missing there), so this uses two small audited packages.
// Without a browser or the network, so also for the tests and tools/app-check.mjs.
import { chacha20poly1305 } from "@noble/ciphers/chacha.js";
import { hkdf } from "@noble/hashes/hkdf.js";
import { hmac } from "@noble/hashes/hmac.js";
import { sha256 } from "@noble/hashes/sha2.js";
import { concatBytes, hexToBytes, utf8ToBytes } from "@noble/hashes/utils.js";

type Bytes = Uint8Array<ArrayBuffer>;

/** The random part of one side. */
export const RANDOM = 32;
/** Texts are filled up with spaces to a multiple of this, so that the length does not tell which button was pressed. */
const BLOCK = 512;
/** The largest message we wait for. A whole race takes a few hundred kilobytes. */
const MAX_MESSAGE = 16 * 1024 * 1024;

/** What a key is for; each has its own numbering. */
export type Use = "open" | "act" | "answer" | "events";

const derive = (key: Uint8Array, salt: Uint8Array, name: string) => hkdf(sha256, key, salt, utf8ToBytes(`companion phone 1 ${name}`), 32);

function nonce(number: number): Uint8Array {
  const out = new Uint8Array(12);
  new DataView(out.buffer).setBigUint64(4, BigInt(number));
  return out;
}

/** Never twice the same number with one key. */
export function seal(key: Uint8Array, number: number, text: string): Bytes {
  const data = utf8ToBytes(text);
  const full = new Uint8Array(Math.ceil(data.length / BLOCK) * BLOCK).fill(32);
  full.set(data);
  return new Uint8Array(chacha20poly1305(key, nonce(number)).encrypt(full));
}

/** Throws when the message was changed, copied, or not meant for this. */
export function unseal(key: Uint8Array, number: number, sealed: Uint8Array): string {
  return new TextDecoder().decode(chacha20poly1305(key, nonce(number)).decrypt(sealed)).trimEnd();
}

/** The keys of one session, from the random parts of the phone and the Mac. */
export function sessionKeys(key: string, phone: Uint8Array, mac: Uint8Array): Record<Use, Uint8Array> {
  const make = (use: Use) => derive(hexToBytes(key), concatBytes(phone, mac), use);
  return { open: make("open"), act: make("act"), answer: make("answer"), events: make("events") };
}

/** The first message: our random part, and proof that we know the key. */
export function hello(key: string, phone: Uint8Array): Bytes {
  return new Uint8Array(concatBytes(phone, hmac(sha256, derive(hexToBytes(key), new Uint8Array(0), "hello"), phone)));
}

export type News = { event: string; payload: unknown };

/** One connection, as the phone sees it. */
export class Session {
  #id: Uint8Array;
  #keys: Record<Use, Uint8Array>;
  #heard = 0;
  #pressed = 0;
  /** The clock of Companion in the last message. It goes along with a button, so that one that was held up does nothing. */
  #clock = 0;

  /** `mac`: the answer to `hello`. */
  constructor(key: string, phone: Uint8Array, mac: Uint8Array) {
    if (mac.length !== RANDOM) throw new Error("not an answer from Companion");
    this.#id = mac;
    this.#keys = sessionKeys(key, phone, mac);
  }

  /** Asks for the stream. */
  open(): Bytes {
    return new Uint8Array(concatBytes(this.#id, seal(this.#keys.open, 0, "")));
  }

  /** The next message of the stream; they only open in order. */
  news(sealed: Uint8Array): News[] {
    const { clock, news } = JSON.parse(unseal(this.#keys.events, this.#heard++, sealed)) as { clock: number; news: News[] };
    this.#clock = clock;
    return news;
  }

  press(act: object): { number: number; body: Bytes } {
    const number = this.#pressed++;
    const sealed = seal(this.#keys.act, number, JSON.stringify({ clock: this.#clock, act }));
    return { number, body: new Uint8Array(concatBytes(this.#id, nonce(number).subarray(4), sealed)) };
  }

  /** The result of the button with this number. */
  answer(number: number, sealed: Uint8Array): unknown {
    return JSON.parse(unseal(this.#keys.answer, number, sealed));
  }
}

/** Cuts the stream into messages; a piece can end halfway one. Each starts with its length. */
export class Messages {
  #rest: Uint8Array = new Uint8Array(0);

  push(part: Uint8Array): Uint8Array[] {
    let rest = this.#rest.length ? concatBytes(this.#rest, part) : part;
    const out: Uint8Array[] = [];
    while (rest.length >= 4) {
      const length = new DataView(rest.buffer, rest.byteOffset).getUint32(0);
      if (length > MAX_MESSAGE) throw new Error("too long");
      if (rest.length < 4 + length) break;
      out.push(rest.subarray(4, 4 + length));
      rest = rest.subarray(4 + length);
    }
    this.#rest = rest;
    return out;
  }
}
