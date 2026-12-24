// The same test vectors as src-tauri/src/phone_seal.rs, so that both sides keep understanding each other.
// @ts-expect-error type error without @types/node package
import { readFileSync } from "node:fs";
import { chacha20poly1305 } from "@noble/ciphers/chacha.js";
import { hkdf } from "@noble/hashes/hkdf.js";
import { sha256 } from "@noble/hashes/sha2.js";
import { bytesToHex, hexToBytes, utf8ToBytes } from "@noble/hashes/utils.js";
import { describe, expect, it } from "vitest";
import { hello, Messages, seal, Session, sessionKeys, unseal, type Use } from "./seal";

const { published, ours } = JSON.parse(readFileSync(new URL("../../../src-tauri/tests/fixtures/phone-seal.json", import.meta.url), "utf8"));
const [phone, mac] = [hexToBytes(ours.phone), hexToBytes(ours.mac)];
const keys = sessionKeys(ours.key, phone, mac);
const session = () => new Session(ours.key, phone, mac);
const events = (number: number, clock: number, news: object[] = []) => seal(keys.events, number, JSON.stringify({ clock, news }));

describe("the encryption of the phone's connection", () => {
  it("gives the published examples", () => {
    const { hkdf: h, cipher: c } = published;
    expect(bytesToHex(hkdf(sha256, hexToBytes(h.key), hexToBytes(h.salt), hexToBytes(h.info), 42))).toBe(h.out);
    expect(bytesToHex(chacha20poly1305(hexToBytes(c.key), hexToBytes(c.nonce), hexToBytes(c.extra)).encrypt(utf8ToBytes(c.text)))).toBe(c.sealed);
  });

  it("speaks the same language as Companion", () => {
    expect(bytesToHex(hello(ours.key, phone))).toBe(ours.phone + ours.hello);
    for (const { use, number, text, sealed } of ours.messages as { use: Use; number: number; text: string; sealed: string }[]) {
      expect(bytesToHex(seal(keys[use], number, text))).toBe(sealed);
      expect(unseal(keys[use], number, hexToBytes(sealed))).toBe(text);
    }
    expect(bytesToHex(session().open())).toBe(ours.mac + ours.messages[0].sealed);
    const pressed = session().press({ do: "pauseAll" });
    expect(bytesToHex(pressed.body)).toBe(`${ours.mac}0000000000000000${ours.messages[1].sealed}`);
  });

  it("opens the stream only in order, once and unchanged", () => {
    const [first, second] = [events(0, 5), events(1, 6, [{ event: "sync", payload: 1 }])];
    const one = session();
    expect(one.news(first)).toEqual([]);
    expect(one.news(second)).toEqual([{ event: "sync", payload: 1 }]);
    // A copy, one too early, one from another session, and one with a change.
    expect(() => one.news(second)).toThrow();
    expect(() => session().news(second)).toThrow();
    expect(() => new Session(ours.key, mac, mac).news(first)).toThrow();
    first[20] ^= 1;
    expect(() => session().news(first)).toThrow();
  });

  it("does not take its own button for an answer, or the answer to another button", () => {
    const one = session();
    const { number, body } = one.press({ do: "back" });
    expect(() => one.answer(number, body.subarray(40))).toThrow();
    expect(() => one.answer(number, seal(keys.answer, number + 1, "{}"))).toThrow();
    expect(one.answer(number, seal(keys.answer, number, '{"ok":true}'))).toEqual({ ok: true });
  });

  it("numbers the buttons and tells how recent they are", () => {
    const one = session();
    one.news(events(0, 1234));
    one.press({ do: "back" });
    const { number, body } = one.press({ do: "back" });
    expect(number).toBe(1);
    expect(unseal(keys.act, 1, body.subarray(40))).toBe('{"clock":1234,"act":{"do":"back"}}');
  });

  it("refuses an answer that is not from Companion", () => {
    expect(() => new Session(ours.key, phone, utf8ToBytes("<html>"))).toThrow();
  });

  it("puts messages together that arrive in pieces", () => {
    const messages = new Messages();
    const stream = Uint8Array.of(0, 0, 0, 2, 7, 8, 0, 0, 0, 0, 0, 0, 0, 1, 9);
    expect([...stream].flatMap((byte) => messages.push(Uint8Array.of(byte))).map((m) => [...m])).toEqual([[7, 8], [], [9]]);
    expect(messages.push(stream).map((m) => [...m])).toEqual([[7, 8], [], [9]]);
    expect(() => messages.push(Uint8Array.of(255, 0, 0, 0))).toThrow();
  });
});
