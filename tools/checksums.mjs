// @ts-nocheck: a plain JavaScript build tool, run by Node; Node type definitions are not installed.
// The checksums of a release: making the list, reading it, and checking its signature.
// Used by tools/release.mjs (makes them) and tools/health-check.mjs (checks them every day). Needs
// nothing but Node itself: the daily check runs without installing packages.
//
// The list has the form `shasum -a 256 -c` reads, which is on every Mac. The signature has the form
// the `minisign` program reads, and is made with the same key as the updates.

import { createHash, createPublicKey, verify } from "node:crypto";

/** The names on the release page. ".txt", so that a double click on a Mac shows it. */
export const CHECKSUMS = "SHA256SUMS.txt";
export const CHECKSUMS_SIGNATURE = `${CHECKSUMS}.minisig`;

export const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

/** One line per file. `files`: pairs of a name and its contents. */
export function checksumList(files) {
  return files.map(([name, bytes]) => `${sha256(bytes)}  ${name}\n`).join("");
}

/** The checksum per file name, or null when the text is not such a list. */
export function parseChecksums(text) {
  const lines = String(text).split("\n").filter(Boolean);
  const parts = lines.map((line) => /^([0-9a-f]{64}) [ *]([\w.-]+)$/.exec(line));
  return lines.length > 0 && parts.every(Boolean) ? new Map(parts.map(([, sum, name]) => [name, sum])) : null;
}

/** Tauri keeps keys and signatures as base64 of the text minisign itself uses. */
export const fromTauri = (text) => Buffer.from(String(text), "base64").toString("utf8");

/** The key as `minisign -P` wants it: the second line of the public key in tauri.conf.json. */
export const minisignKey = (pubkey) => fromTauri(pubkey).split("\n")[1]?.trim() ?? "";

/** What Node needs in front of the 32 bytes of an Ed25519 key (RFC 8410). */
const ED25519_PREFIX = Buffer.from("302a300506032b6570032100", "hex");

/**
 * Checks a minisign signature. Gives the trusted comment (which is signed as well), or null when
 * the signature is damaged, belongs to another key or to other contents.
 * Form: https://jedisct1.github.io/minisign/#signature-format
 * @param {string} pubkey as in tauri.conf.json
 */
export function checkSignature(bytes, signature, pubkey) {
  const lines = String(signature).split("\n").map((line) => line.trim());
  const comment = /^trusted comment: (.*)$/.exec(lines[2] ?? "")?.[1];
  const key = Buffer.from(minisignKey(pubkey), "base64");
  const made = Buffer.from(lines[1] ?? "", "base64");
  const whole = Buffer.from(lines[3] ?? "", "base64");
  if (comment === undefined || key.length !== 42 || made.length !== 74 || whole.length !== 64) return null;
  // "ED": made over the BLAKE2b hash, the only form Tauri makes. Then the number of the key.
  if (made.toString("latin1", 0, 2) !== "ED" || !made.subarray(2, 10).equals(key.subarray(2, 10))) return null;
  const publicKey = createPublicKey({ key: Buffer.concat([ED25519_PREFIX, key.subarray(10)]), format: "der", type: "spki" });
  const good =
    verify(null, createHash("blake2b512").update(bytes).digest(), publicKey, made.subarray(10)) &&
    verify(null, Buffer.concat([made.subarray(10), Buffer.from(comment, "utf8")]), publicKey, whole);
  return good ? comment : null;
}

/** The version a signature was made for (`tauri signer sign --app-version`), or null. */
export function signedVersion(comment) {
  return comment?.split("\t").find((part) => part.startsWith("version:"))?.slice("version:".length) ?? null;
}
