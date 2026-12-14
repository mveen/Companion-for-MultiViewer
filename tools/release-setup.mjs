// @ts-nocheck: a plain JavaScript build tool, run by Node; Node type definitions are not installed.
// `npm run release:setup`: prepares this Mac for `npm run release`, once.
//  - Makes the update-signing key pair in ~/.tauri (only when it is not there yet),
//    with a random password kept in the login keychain, and puts the public key in
//    src-tauri/tauri.conf.json (commit that change).
//  - Without the GitHub CLI (gh), asks for a GitHub token and keeps it in the login keychain.
// Nothing secret is written into the repository.

import { execFileSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { KEY_PATH, KEYCHAIN_KEY_PASSWORD, KEYCHAIN_TOKEN, keychain } from "./release.mjs";

const ROOT = new URL("..", import.meta.url).pathname;
const TAURI_CONF = join(ROOT, "src-tauri", "tauri.conf.json");

function storeInKeychain(service, secret) {
  execFileSync("security", ["add-generic-password", "-U", "-a", process.env.USER ?? "", "-s", service, "-w", secret], {
    stdio: "ignore",
  });
}

/** Asks a question without showing what is typed or pasted. */
function askHidden(question) {
  return new Promise((resolve) => {
    const rl = createInterface({ input: process.stdin, output: process.stdout, terminal: true });
    rl._writeToOutput = (text) => {
      if (text.includes(question)) process.stdout.write(text);
    };
    rl.question(question, (answer) => {
      rl.close();
      process.stdout.write("\n");
      resolve(answer.trim());
    });
  });
}

function makeKey() {
  if (existsSync(KEY_PATH)) {
    console.log(`✔ Signing key already there: ${KEY_PATH}`);
    return;
  }
  mkdirSync(dirname(KEY_PATH), { recursive: true });
  const password = randomBytes(24).toString("base64url");
  storeInKeychain(KEYCHAIN_KEY_PASSWORD, password);
  const tauri = join(ROOT, "node_modules", ".bin", "tauri");
  execFileSync(tauri, ["signer", "generate", "--ci", "-w", KEY_PATH, "-p", password], { stdio: "ignore" });
  console.log(`✔ Made the signing key: ${KEY_PATH}`);
  console.log(`  Its password is in the login keychain as "${KEYCHAIN_KEY_PASSWORD}".`);
}

function putPublicKey() {
  const pub = readFileSync(`${KEY_PATH}.pub`, "utf8").trim();
  const text = readFileSync(TAURI_CONF, "utf8");
  const conf = JSON.parse(text);
  if (conf.plugins.updater.pubkey === pub) {
    console.log("✔ The public key in tauri.conf.json matches.");
    return;
  }
  writeFileSync(TAURI_CONF, text.replace(JSON.stringify(conf.plugins.updater.pubkey), JSON.stringify(pub)));
  console.log("✔ Put the public key in src-tauri/tauri.conf.json. Commit this change.");
}

function hasGitHubCli() {
  try {
    return String(execFileSync("gh", ["auth", "token"], { stdio: ["ignore", "pipe", "ignore"] })).trim() !== "";
  } catch {
    return false;
  }
}

async function storeToken() {
  if (hasGitHubCli()) {
    console.log("✔ The GitHub CLI is signed in; its token is used.");
    return;
  }
  if (keychain(KEYCHAIN_TOKEN)) {
    console.log(`✔ GitHub token already in the keychain ("${KEYCHAIN_TOKEN}").`);
    return;
  }
  console.log("\nMake a token on GitHub: Settings > Developer settings > Personal access tokens >");
  console.log('Fine-grained tokens, for your account, with "Administration" and "Contents": read and write');
  console.log("(Administration only to make the public downloads repository once). Paste it below (it stays hidden).");
  const token = await askHidden("GitHub token: ");
  if (!token) {
    console.log("No token given; run this again when you have one.");
    return;
  }
  storeInKeychain(KEYCHAIN_TOKEN, token);
  console.log(`✔ Stored the token in the login keychain ("${KEYCHAIN_TOKEN}").`);
}

makeKey();
putPublicKey();
await storeToken();
console.log(`
Keep a backup of the signing key in your password manager:
  - the file ${KEY_PATH}
  - its password (Keychain Access > "${KEYCHAIN_KEY_PASSWORD}").
Without them, installed copies of Companion can never be updated again.
`);
