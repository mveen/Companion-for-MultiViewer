// Starts the real app on Linux against the fake MultiViewer and looks from the outside whether
// it works: the window, the data, the way back to MultiViewer, and no crash. GitHub runs it with
// every pull request (.github/workflows/ci.yml).
//
//   npm run app-check                    # builds the app first
//   npm run app-check -- --app <file>    # checks an app that was already built
//
// Needs Linux with the libraries of Tauri, and the packages xvfb and x11-utils. It uses its own
// screen and its own empty settings, so it changes nothing of yours, and no internet.
//
// The app has no special entrance for this. A settings file says which windows belong to a race,
// as if you had saved that setup yourself, and the web server for the phone tells what the app
// knows. The Director window is one of them, because the phone hears from its page whether it
// can choose a driver: only possible when that page runs and has received the race.

import { spawn, spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { hello, Messages, RANDOM, Session } from "../src/lib/phone/seal.ts";

const path = (p) => fileURLToPath(new URL(`../${p}`, import.meta.url));
const config = JSON.parse(readFileSync(path("src-tauri/tauri.conf.json"), "utf8"));
const title = (label) => config.app.windows.find((w) => w.label === label).title;

/** The same as `PORT` in src-tauri/src/phone.rs. */
const PHONE_PORT = 10133;
/** Wide enough for an overlay on either side of the settings window. */
const SCREEN = { x: 0, y: 0, w: 2200, h: 1200 };
const SETUP = {
  name: "Check",
  session: "race",
  windows: { battles: { x: 10, y: 20, w: 500, h: 300 }, director: { x: 1700, y: 20, w: 440, h: 520 } },
  screens: [SCREEN],
};
/** A window on a screen that is not connected now. */
const ELSEWHERE = { radar: { x: 4000, y: 100, w: 400, h: 400 } };
/** For each step. It normally takes a few seconds; a busy computer may need more. */
const WAIT_MS = 60_000;
/** After everything works, the app must keep running this long. */
const STAY_MS = 10_000;
/** An empty window has one or two colours; letters with soft edges give many more. */
const MIN_COLOURS = 20;
/** An address where nothing answers: no internet. */
const NOWHERE = "http://127.0.0.1:9";

const started = [];
const dir = mkdtempSync(join(tmpdir(), "companion-app-check-"));
const logs = { app: "", mock: "" };

function start(command, args, options) {
  // In a group of its own, so that the helpers of the app (WebKit) stop with it.
  /** @type {import("node:child_process").ChildProcessWithoutNullStreams & { failed?: string }} */
  const child = spawn(command, args, { detached: true, ...options });
  child.on("error", (e) => (child.failed = e.message));
  started.push(child);
  return child;
}

const running = (child) => !child.failed && child.exitCode === null && child.signalCode === null;

async function stopAll() {
  for (const signal of ["SIGTERM", "SIGKILL"]) {
    for (const child of started) {
      if (!child.pid) continue;
      try {
        process.kill(-child.pid, signal);
      } catch {
        // Already gone.
      }
    }
    for (let i = 0; i < 30 && started.some(running); i++) await sleep(100);
  }
}

const crashLog = () => join(dir, "data", config.identifier, "logs", "crash.log");

/** Throws if the app is no longer well. */
function alive(app) {
  if (!running(app)) throw new Error(`the app stopped (${app.failed ?? app.signalCode ?? `exit code ${app.exitCode}`})`);
  if (existsSync(crashLog())) throw new Error(`the app crashed:\n${readFileSync(crashLog(), "utf8")}`);
}

async function until(what, app, check) {
  const end = Date.now() + WAIT_MS;
  let why = "";
  while (Date.now() < end) {
    alive(app);
    try {
      if (await check()) {
        console.log(`✓ ${what}`);
        return;
      }
    } catch (e) {
      why = ` (${e.message})`;
    }
    await sleep(200);
  }
  throw new Error(`not within ${WAIT_MS / 1000} s: ${what}${why}`);
}

function freePort(port = 0) {
  return new Promise((done, fail) => {
    const server = createServer();
    server.once("error", () => fail(new Error(`port ${port} is in use; is Companion running?`)));
    server.listen(port, "0.0.0.0", () => {
      const { port: found } = /** @type {import("node:net").AddressInfo} */ (server.address());
      server.close(() => done(found));
    });
  });
}

/** An empty screen in memory; `-fbdir` also puts its picture in a file. */
async function startScreen() {
  const size = `${SCREEN.w}x${SCREEN.h}x24`;
  const args = ["-displayfd", "1", "-screen", "0", size, "-fbdir", dir, "-nolisten", "tcp"];
  const screen = start("Xvfb", args, { stdio: ["ignore", "pipe", "ignore"] });
  let number = "";
  screen.stdout.on("data", (text) => (number += text));
  for (let i = 0; i < 100 && !number.includes("\n") && running(screen); i++) await sleep(100);
  if (!number.includes("\n")) throw new Error(`Xvfb does not start: ${screen.failed ?? "no answer"}`);
  return `:${number.trim()}`;
}

/** Where a visible window is, or nothing. */
function findWindow(display, name) {
  const { stdout, error } = spawnSync("xwininfo", ["-display", display, "-name", name], { encoding: "utf8" });
  if (error) throw error;
  const number = (label) => Number(stdout.match(new RegExp(`${label}:\\s+(-?\\d+)`))?.[1]);
  if (!stdout.includes("IsViewable")) return null;
  return { x: number("Absolute upper-left X"), y: number("Absolute upper-left Y"), w: number("Width"), h: number("Height") };
}

/** How many colours a part of the screen has. The file is in the XWD format of X11. */
function colours({ x, y, w, h }) {
  const file = readFileSync(join(dir, "Xvfb_screen0"));
  const header = (i) => file.readUInt32BE(i * 4);
  const data = header(0) + header(19) * 12;
  const seen = new Set();
  for (let row = Math.max(0, y); row < Math.min(y + h, header(5)); row++)
    for (let column = Math.max(0, x); column < Math.min(x + w, header(4)); column++)
      seen.add(file.readUInt32LE(data + row * header(12) + column * 4));
  return seen.size;
}

const post = (path, body) => fetch(`http://127.0.0.1:${PHONE_PORT}${path}`, { method: "POST", body });

/** Listens like a phone, with the encryption of the real page, and remembers the newest value of everything it hears. */
async function listen(key, heard) {
  const random = randomBytes(RANDOM);
  const greeting = await post("/api/hello", hello(key, random));
  if (greeting.status !== 200) throw new Error(`the phone got ${greeting.status}`);
  const session = new Session(key, random, new Uint8Array(await greeting.arrayBuffer()));
  const response = await post("/api/events", session.open());
  if (response.status !== 200) throw new Error(`the phone got ${response.status}`);
  void (async () => {
    const messages = new Messages();
    for await (const part of response.body ?? [])
      for (const sealed of messages.push(part))
        for (const { event, payload } of session.news(sealed)) heard[event] = { payload, at: Date.now() };
  })().catch(() => {}); // The app stopped: `alive` tells. A message that does not open: nothing new is heard.
  return session;
}

function run(command, args) {
  if (spawnSync(command, args, { cwd: path("."), stdio: "inherit" }).status !== 0) throw new Error(`${command} failed`);
}

function build() {
  const cargo = ["build", "--manifest-path", path("src-tauri/Cargo.toml"), "--features", "tauri/custom-protocol"];
  run("npm", ["run", "build"]);
  run("cargo", cargo);
  return join(process.env.CARGO_TARGET_DIR ?? path("src-tauri/target"), "debug", "companion-for-multiviewer");
}

async function check() {
  const given = process.argv.indexOf("--app");
  if (process.platform !== "linux") throw new Error("this check only works on Linux");
  if (given > 0 && !process.argv[given + 1]) throw new Error("--app needs a file");
  const binary = given > 0 ? resolve(process.argv[given + 1]) : build();
  await freePort(PHONE_PORT);

  const key = randomBytes(32).toString("hex");
  const settings = join(dir, "config", config.identifier);
  for (const folder of [settings, join(dir, "run")]) mkdirSync(folder, { recursive: true, mode: 0o700 });
  writeFileSync(join(settings, "phone.json"), JSON.stringify({ enabled: true, key }));
  writeFileSync(join(settings, "window-setups.json"), JSON.stringify([SETUP]));
  const positions = join(settings, "window-positions.json");
  writeFileSync(positions, JSON.stringify(ELSEWHERE));

  const display = await startScreen();
  const port = await freePort();
  const keep = (child, name) => {
    for (const stream of [child.stdout, child.stderr]) stream.on("data", (text) => (logs[name] += text));
    return child;
  };
  keep(start(process.execPath, [path("tools/mock-multiviewer.mjs")], { env: { ...process.env, MODE: "race", PORT: String(port) } }), "mock");
  const env = {
    PATH: process.env.PATH,
    LANG: "C.UTF-8",
    HOME: dir,
    XDG_CONFIG_HOME: join(dir, "config"),
    XDG_DATA_HOME: join(dir, "data"),
    XDG_CACHE_HOME: join(dir, "cache"),
    XDG_RUNTIME_DIR: join(dir, "run"),
    DISPLAY: display,
    // Otherwise GTK starts services that would stay behind.
    DBUS_SESSION_BUS_ADDRESS: "disabled:",
    NO_AT_BRIDGE: "1",
    // Without a graphics card the pages stay empty otherwise.
    WEBKIT_DISABLE_DMABUF_RENDERER: "1",
    COMPANION_MV_URL: `http://127.0.0.1:${port}/api/graphql`,
    COMPANION_OPENF1_URL: NOWHERE,
    COMPANION_CIRCUIT_URL: NOWHERE,
    // The search for updates.
    HTTPS_PROXY: NOWHERE,
  };
  const app = keep(start(binary, [], { env, cwd: dir }), "app");

  const heard = {};
  let phone;
  await until("the app starts and answers a paired phone", app, async () => (phone = await listen(key, heard)));
  await until("it is connected and has the race of the fake MultiViewer", app, () => {
    const norris = heard.field?.payload?.cars?.some((car) => car.tla === "NOR");
    return heard.connection?.payload?.kind === "connected" && norris;
  });
  for (const label of ["config", "battles", "director"]) {
    await until(`the window "${title(label)}" is on the screen and has a picture`, app, () => {
      const place = findWindow(display, title(label));
      if (!place) throw new Error("no such window");
      const found = colours(place);
      if (found < MIN_COLOURS) throw new Error(`${found} colours`);
      return true;
    });
  }
  await until("opening the setup keeps the place of a window on a screen that is not connected", app, () => {
    const saved = JSON.parse(readFileSync(positions, "utf8"));
    return saved.battles?.x === SETUP.windows.battles.x && saved.radar?.x === ELSEWHERE.radar.x;
  });
  await until("the Director window works with the race", app, () => heard["director-state"]?.payload?.canNext === true);
  await until("a jump back on the phone reaches MultiViewer", app, async () => {
    const { number, body } = phone.press({ do: "back" });
    const answer = await post("/api/do", body);
    if (answer.status !== 200) throw new Error(`the phone got ${answer.status}`);
    const { ok, error } = phone.answer(number, new Uint8Array(await answer.arrayBuffer()));
    if (!ok) throw new Error(error);
    return / seek /.test(logs.mock);
  });

  const end = Date.now() + STAY_MS;
  while (Date.now() < end) {
    alive(app);
    await sleep(200);
  }
  if (Date.now() - heard.field.at > STAY_MS / 2) throw new Error("no new data any more");
  if (/panicked at/.test(logs.app)) throw new Error("something in the app panicked");
  console.log(`✓ it keeps running and following for ${STAY_MS / 1000} s`);
}

for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => void stopAll().then(() => process.exit(1)));
let code = 0;
try {
  await check();
} catch (e) {
  code = 1;
  console.error(`✗ ${e.message}`);
  for (const [name, text] of Object.entries(logs)) if (text) console.error(`--- last lines of the ${name}\n${text.slice(-3000)}`);
}
await stopAll();
rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
process.exit(code);
