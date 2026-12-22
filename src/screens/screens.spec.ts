// Opens every window of the built app in a real browser, with example data, in both
// languages, and checks that it shows what it should without errors.
// Run with `npm run build && npm run test:screens`.
// @ts-expect-error type error without @types/node package
import { existsSync, readdirSync, readFileSync } from "node:fs";
// @ts-expect-error type error without @types/node package
import process from "node:process";
import { chromium, type Browser, type BrowserContext, type Page } from "playwright-core";
import { preview, type PreviewServer } from "vite";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { cameBack, crashed, flags, practised, quali, race, sync, waiting, type Capture } from "./data";
import { installFakeCore, type FakeCore, type FakeWindow } from "./fakeCore";

type Screen = {
  data: Capture;
  /** Text that must be visible: proof that the data reached the screen. */
  shows: string[];
  away?: unknown;
  /** Sent after opening, for windows that only react to something new. */
  event?: { name: string; payload: unknown };
  /** Shows nothing until something happens. */
  emptyWhileWaiting?: boolean;
};

// One entry per folder in src/routes; a new window without an entry fails the test.
const SCREENS: Record<string, Screen> = {
  battles: { data: race, shows: ["LEC"] },
  config: { data: race, shows: ["Companion"] },
  crash: { data: crashed, shows: ["Colapinto"], emptyWhileWaiting: true },
  crossover: { data: race, shows: ["S1", "S3"] },
  director: { data: race, shows: ["VER"] },
  driver: { data: race, shows: ["Hamilton", "Ferrari"] },
  longruns: { data: practised, shows: ["VER", "HAM"] },
  missed: { data: race, shows: ["HAM"], away: cameBack, emptyWhileWaiting: true },
  moments: { data: flags, shows: ["COL"] },
  pits: { data: race, shows: ["HAM"] },
  potential: { data: quali, shows: ["Hamilton"] },
  quali: { data: quali, shows: ["Hamilton"] },
  racecontrol: {
    data: flags,
    shows: ["COL"],
    event: { name: "raceControl", payload: flags.raceControl.find((m) => JSON.stringify(m).includes("COL")) },
    emptyWhileWaiting: true,
  },
  radar: { data: race, shows: ["Zandvoort"] },
  sectors: { data: flags, shows: ["7", "12"] },
  tyres: { data: race, shows: ["HAM"] },
};

const root = new URL("../../", import.meta.url);
type WindowConfig = { label: string; url: string; width: number; height: number };
const windows: WindowConfig[] = JSON.parse(readFileSync(new URL("src-tauri/tauri.conf.json", root), "utf8")).app.windows;

let server: PreviewServer;
let browser: Browser;
let base = "";

beforeAll(async () => {
  if (!existsSync(new URL("build/index.html", root))) throw new Error("Run `npm run build` first.");
  server = await preview({ root: root.pathname, preview: { port: 4179, host: "127.0.0.1" }, logLevel: "error" });
  base = server.resolvedUrls!.local[0];
  // Chrome as installed on this computer, or the browser CHROME_PATH points to.
  const executablePath: string | undefined = process.env.CHROME_PATH;
  browser = await chromium.launch(executablePath ? { executablePath } : { channel: "chrome" });
});

afterAll(async () => {
  await browser?.close();
  await server?.close();
});

type Opened = { page: Page; context: BrowserContext; problems: string[] };

async function open(name: string, locale: string, data: Capture, away: unknown = null): Promise<Opened> {
  const config = windows.find((w) => w.url === `/${name}`)!;
  const context = await browser.newContext({ viewport: { width: config.width, height: config.height } });
  const page = await context.newPage();
  const problems: string[] = [];
  page.on("pageerror", (e) => problems.push(`error: ${e.message}`));
  page.on("console", (m) => {
    // The internet is cut off below, so a failed download is expected.
    if (m.type() === "error" && !m.text().startsWith("Failed to load resource")) problems.push(`console: ${m.text()}`);
  });
  await context.route((url) => !url.href.startsWith(base), (route) => route.abort());
  await page.clock.install({ time: data.at });
  const core: FakeCore = {
    label: config.label,
    answers: {
      current_state: data.shared,
      sync_status: sync,
      away_status: away,
      placing_state: [],
      overlay_visibility: { [config.label]: true },
      on_top_state: {},
      window_bounds: [0, 0, config.width, config.height],
      setups_state: { setups: [], screens: [] },
      set_shortcuts: {},
      set_crash_display_seconds: null,
      set_sync_config: null,
      director_screens: [{ id: "4", tla: "VER", director: true }],
      director_cut: { ok: true },
      set_window_bounds: null,
    },
    storage: { "companion.locale": locale, "companion.settings": JSON.stringify({ drivers: ["44", "", "", ""] }) },
  };
  await page.addInitScript(installFakeCore, core);
  await page.goto(`${base}${name}`);
  return { page, context, problems };
}

/** Mistakes that show up as text: a missing translation, a value that is not there. */
async function check({ page, context, problems }: Opened) {
  const text = await page.locator("body").innerText();
  expect(text).not.toMatch(/undefined|NaN|\[object Object\]/);
  expect(await page.evaluate(() => (window as unknown as FakeWindow).__unknownCommands)).toEqual([]);
  expect(problems).toEqual([]);
  await context.close();
  return text;
}

it("covers every window", () => {
  const routes = readdirSync(new URL("src/routes/", root), { withFileTypes: true })
    .filter((e: { isDirectory(): boolean }) => e.isDirectory())
    .map((e: { name: string }) => e.name);
  expect(Object.keys(SCREENS).sort()).toEqual(routes.sort());
});

describe.each(Object.entries(SCREENS))("%s", (name, screen) => {
  it.concurrent.each(["en", "nl"])("shows its data (%s)", async (locale) => {
    const opened = await open(name, locale, screen.data, screen.away);
    const { page } = opened;
    if (screen.event) {
      const send = ({ name, payload }: { name: string; payload: unknown }) => (window as unknown as FakeWindow).__emit(name, payload);
      await expect.poll(() => page.evaluate(send, screen.event!)).toBeGreaterThan(0);
    }
    for (const text of screen.shows) await page.getByText(text).filter({ visible: true }).first().waitFor({ timeout: 5000 });
    await check(opened);
  });

  it.concurrent("opens without a session", async () => {
    const opened = await open(name, "en", waiting);
    await opened.page.locator("main").first().waitFor({ state: "attached" });
    await opened.page.waitForTimeout(300);
    const text = await check(opened);
    if (!screen.emptyWhileWaiting) expect(text.trim()).not.toBe("");
  });
});
