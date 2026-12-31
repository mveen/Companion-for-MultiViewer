// Opens every window of the built app in a real browser, with example data, in every
// language, and checks that it shows what it should without errors.
// Run with `npm run build && npm run test:screens`.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import process from "node:process";
import { chromium, type Browser, type BrowserContext, type Page } from "playwright-core";
import { preview, type PreviewServer } from "vite";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { cameBack, crashed, flags, onCircuit, practised, quali, race, safetyCar, sync, waiting, type Capture } from "./data";
import { SUPPORTED_LOCALES } from "../lib/i18n/core";
import { LINE_MIN_WIDTH, lineHeight, PANEL_MIN_HEIGHT } from "../lib/driverLine";
import type { PitBoard, PitStop, Quali } from "../lib/coreTypes";
import type { Field } from "../lib/race";
import { MAP_WINDOW } from "../lib/trackMap";
import { minSize, type WindowName } from "../lib/windows";
import { digitWidths } from "./digits";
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

// Two drivers for whom the core can say how the sector they are in is going.
const cars = (quali.shared.quali as Quali).cars.map((c) => ({ ...c, running: { HAM: 0.12, RUS: -0.19 }[c.tla] ?? null }));
const estimating: Capture = { ...quali, shared: { ...quali.shared, quali: { ...(quali.shared.quali as Quali), cars } } };

// One entry per folder in src/routes; a new window without an entry fails the test.
const SCREENS: Record<string, Screen> = {
  battles: { data: race, shows: ["LEC"] },
  config: { data: race, shows: ["Companion"] },
  crash: { data: crashed, shows: ["Colapinto"], emptyWhileWaiting: true },
  crossover: { data: race, shows: ["S1", "S3"] },
  director: { data: race, shows: ["LEC"] },
  driver: { data: race, shows: ["Hamilton", "Ferrari"] },
  flying: { data: estimating, shows: ["P?", "~ −0.2", "~ +0.1"] },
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

async function open(name: string, locale: string, data: Capture, away: unknown = null, settings: object = {}, answers: object = {}): Promise<Opened> {
  const config = windows.find((w) => w.url === `/${name}`)!;
  const context = await browser.newContext({ viewport: { width: config.width, height: config.height }, screen: { width: 1440, height: 900 } });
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
      own_fonts: {},
      set_shortcuts: {},
      set_menu_texts: null,
      set_crash_display_seconds: null,
      set_car_positions: null,
      click_driver: null,
      set_sync_config: null,
      set_lights_config: null,
      phone_status: { enabled: false, error: null, phones: 0, addresses: [] },
      lights_status: { bridge: null, error: null, showing: null },
      director_screens: [{ id: "4", tla: "VER", director: true, onScreen: true }],
      director_cut: { ok: true },
      set_window_bounds: null,
      grow_window: null,
      bring_window_here: null,
      set_placing: null,
      ...answers,
    },
    storage: { "companion.locale": locale, "companion.settings": JSON.stringify({ drivers: ["44", "", "", ""], ...settings }) },
  };
  await page.addInitScript(installFakeCore, core);
  await page.goto(`${base}${name}`);
  return { page, context, problems };
}

/** A font of the app itself, as if you chose the file. */
const fontFile = (font: string, weight: number) =>
  readFileSync(new URL(`node_modules/@fontsource/${font}/files/${font}-latin-${weight}-normal.woff2`, root)).toString("base64");

/** Lets the core answer with these fonts from now on, and say that they changed. */
const changeFonts = (page: Page, own: object) =>
  page.evaluate((own) => {
    const fake = window as unknown as FakeWindow;
    fake.__answers.own_fonts = own;
    fake.__emit("fonts-changed", null);
  }, own);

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
    .map((e: { name: string }) => e.name)
    // Not a window: the page for the phone, see phone.spec.ts.
    .filter((name: string) => name !== "phone");
  expect(Object.keys(SCREENS).sort()).toEqual(routes.sort());
});

describe.each(Object.entries(SCREENS))("%s", (name, screen) => {
  it.concurrent.each(SUPPORTED_LOCALES)("shows its data (%s)", async (locale) => {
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

it.concurrent.each(["driver", "sectors", "config"])("%s says that the live timing stands still", async (name) => {
  const opened = await open(name, "en", { ...race, shared: { ...race.shared, dataIssues: ["stalled"] } });
  await opened.page.getByText(name === "config" ? /live timing stands still/ : "Old data").first().waitFor({ timeout: 5000 });
  await check(opened);
});

describe("the filters of Moments", () => {
  const away = { ...cameBack, backAt: flags.at - 3_600_000 };
  const back = { ...away, state: "away" };

  // The order in which the words go when the window gets narrower.
  it.concurrent("give up their words one step at a time", async ({ expect }) => {
    const opened = await open("moments", "en", flags, away);
    const { page } = opened;
    const words = () => page.locator("nav button").evaluateAll((all) => all.map((b) => (b.textContent ?? "").trim()).join("|"));
    await page.getByRole("button", { name: "Incidents" }).click();
    const seen: string[] = [];
    for (let width = 800; width >= 240; width -= 10) {
      await page.setViewportSize({ width, height: 400 });
      await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
      const now = await words();
      if (now !== seen.at(-1)) seen.push(now);
    }
    expect(seen[0]).toMatch(/^All\|Incidents\|Penalties\|My drivers\|What I missed\|Step away/);
    expect(seen.slice(1)).toEqual([
      "All|Incidents|Penalties|My drivers|What I missed|",
      "All|Incidents|Penalties|Drivers|Missed|",
      "|Incidents|Penalties|Drivers|Missed|",
      "|Incidents||||",
      "|||||",
    ]);
    await page.getByRole("button", { name: "What I missed" }).click();
    await page.setViewportSize({ width: 800, height: 400 });
    await expect.poll(words).toMatch(/What I missed\|Step away/);
    await check(opened);
  });

  it.concurrent.for(SUPPORTED_LOCALES)("fit on one row at the smallest size, whatever is chosen (%s)", async (locale, { expect }) => {
    for (const [status, textSize] of [[away, 14], [away, 10], [back, 14]] as const) {
      const opened = await open("moments", locale, flags, status, { textSize });
      const { page } = opened;
      await page.setViewportSize(minSize("moments"));
      const buttons = page.locator("nav button");
      const last = (await buttons.count()) - 1;
      for (let i = 0; i < last; i++) {
        await buttons.nth(i).click();
        const row = () => page.locator("nav").evaluate((nav) => {
          const boxes = [...nav.children].map((b) => b.getBoundingClientRect());
          return { rows: new Set(boxes.map((b) => b.top)).size, inside: boxes.every((b) => b.right <= innerWidth), named: nav.querySelector(".on")?.textContent?.trim() !== "" };
        });
        await expect.poll(row).toEqual({ rows: 1, inside: true, named: true });
      }
      await check(opened);
    }
  });

  it.concurrent("stay within the window with the largest text", async ({ expect }) => {
    const opened = await open("moments", "de", flags, away, { textSize: 32 });
    const { page } = opened;
    await page.setViewportSize(minSize("moments"));
    await expect.poll(() => page.locator("nav button").evaluateAll((all) => all.every((b) => b.getBoundingClientRect().right <= innerWidth))).toBe(true);
    await check(opened);
  });
});

describe("My driver behind the Safety Car", () => {
  it.concurrent.each([
    { width: 300, bar: false },
    { width: 640, bar: true },
  ])("shows where he comes out, with the bar only when there is room ($width px)", async ({ width, bar }) => {
    const opened = await open("driver", "en", safetyCar);
    const { page } = opened;
    await page.setViewportSize({ width, height: 520 });
    // 3.3 s + 10.2 s: P13, 0.6 s behind Sainz and 1.9 s ahead of Alonso.
    const after = page.locator(".after");
    await after.waitFor();
    expect((await after.innerText()).replace(/\s+/g, " ")).toBe("After the stop P13 Ahead SAI 0.6 s Behind ALO 1.9 s");
    expect(await page.locator(".track").isVisible()).toBe(bar);
    // The cars right around him are within a second, but nobody may overtake now.
    const text = await check(opened);
    expect(text).toContain("0.6 s");
    expect(text).not.toContain("In overtake range");
  });

  it.concurrent("says that a crashed car stands on track instead of what a stop costs", async () => {
    const field = safetyCar.shared.field as Field;
    const cars = field.cars.map((c) => (c.number === "44" ? { ...c, stopped: true } : c));
    const opened = await open("driver", "en", { ...safetyCar, shared: { ...safetyCar.shared, field: { ...field, cars } } });
    await opened.page.getByText("Stopped on track").waitFor();
    expect(await check(opened)).not.toMatch(/Safety Car|After the stop/);
  });

  it.concurrent("shows the overtake range again when the track is clear", async () => {
    const clear = { ...safetyCar, shared: { ...safetyCar.shared, snapshot: race.shared.snapshot } };
    const opened = await open("driver", "en", clear);
    await opened.page.getByText("In overtake range").first().waitFor({ timeout: 5000 });
    await check(opened);
  });
});

describe("a time penalty that is still open", () => {
  const penalised = { drivers: ["16", "", "", ""], pitDriver: "" };

  it.concurrent("counts in what a stop costs him", async () => {
    const opened = await open("pits", "en", safetyCar, null, penalised);
    // 1.0 s + 10.2 s + 5 s: behind Stroll (16.1), not in P11.
    const row = opened.page.locator("tr.mine");
    await row.waitFor();
    expect((await row.innerText()).replace(/\s+/g, " ")).toMatch(/^P2 LEC ?\+5 s .*P15 – −13/);
    await check(opened);
  });

  it.concurrent("shows in My driver which place he would have with it", async () => {
    const opened = await open("driver", "en", safetyCar, null, penalised);
    await opened.page.getByText("P7 if all open penalties are added").waitFor();
    await check(opened);
  });

  it.concurrent("stands next to his name in the battle radar", async () => {
    const pits = { ...(race.shared.pits as object), penalties: [{ number: "16", seconds: 5 }] };
    const opened = await open("battles", "en", { ...race, shared: { ...race.shared, pits } });
    await opened.page.locator(".cars .penalty").first().waitFor();
    expect(await check(opened)).toContain("+5 s = penalty still to serve");
  });
});

it.concurrent("resizes a window while it is being placed, until it is locked", async ({ expect }) => {
  const opened = await open("driver", "en", race, null, {}, { placing_state: ["driver1"] });
  const { page } = opened;
  const { width, height } = page.viewportSize()!;
  const calls = (command: string) => page.evaluate((name) => (window as unknown as FakeWindow).__calls.filter((c) => c.command === name), command);
  const last = async () => (await calls("set_window_bounds")).at(-1)?.args;
  await page.locator(".handle").last().waitFor();
  expect(await page.locator(".handle").count()).toBe(8);
  const min = { minW: minSize("driver").width, minH: PANEL_MIN_HEIGHT };
  // Once by itself, to see whether the window fits its view.
  await expect.poll(async () => (await calls("window_bounds")).length).toBe(1);
  await page.mouse.move(width - 5, height - 5);
  await page.mouse.down();
  // The size it starts from has to come back from the core.
  await expect.poll(async () => (await calls("window_bounds")).length).toBe(2);
  await page.mouse.move(width + 35, height + 15);
  await expect.poll(last).toEqual({ x: 0, y: 0, w: width + 40, h: height + 20, ...min });
  await page.mouse.up();
  await page.mouse.move(width - 40, height - 40);
  await page.waitForTimeout(100);
  expect(await last()).toMatchObject({ w: width + 40, h: height + 20 });
  await page.keyboard.press("Escape");
  await expect.poll(() => page.locator(".handle").count()).toBe(0);
  await check(opened);
});

it.concurrent.each([true, false])("shows the two-compound column only when wanted (%s)", async (tyresShowRule) => {
  const opened = await open("tyres", "en", race, null, { tyresShowRule });
  await opened.page.getByText("HAM").first().waitFor();
  expect(await opened.page.getByText("Two compounds").count()).toBe(tyresShowRule ? 1 : 0);
  await check(opened);
});

it.concurrent.each([true, false])("the knockout board shows a bar per flying lap only when wanted (%s)", async (qualiLapBars) => {
  const opened = await open("quali", "en", quali, null, { qualiLapBars });
  await opened.page.getByText("Hamilton").first().waitFor();
  expect((await opened.page.locator(".lap").count()) > 0).toBe(qualiLapBars);
  await check(opened);
});

describe("the flying laps", () => {
  const q2 = quali.shared.quali as Quali;
  const withCars = (change: (c: Quali["cars"][number]) => object) => ({ ...quali.shared.quali as Quali, cars: q2.cars.map((c) => ({ ...c, ...change(c) })) });
  const running = { phase: "lap", afterOutLap: true, lapMs: 78_700, finished: null } as const;
  const openQuali = (locale: string, data: Quali) => open("flying", locale, { ...quali, shared: { ...quali.shared, quali: data } });

  it.concurrent.for(SUPPORTED_LOCALES)("leave room for the longest name and the lap time at the usual size (%s)", async (locale, { expect }) => {
    const opened = await openQuali(locale, withCars(() => ({ ...running, name: "VERSTAPPEN" })));
    const { page } = opened;
    await page.locator("li .lap").first().waitFor();
    const cut = await page.locator("h1, li .name, li .name b, li .times").evaluateAll((all) => all.filter((e) => e.scrollWidth > e.clientWidth).map((e) => e.textContent));
    expect(cut).toEqual([]);
    await check(opened);
  });

  it.concurrent("say which place is expected and which is real, and slide away when done", async ({ expect }) => {
    const [first, second] = q2.cars;
    const state = (finished: object | null) => withCars((c) => (c === first ? { ...running, sectors: [28, 30], toBeat: [28.1, 30.1, 29], bestSectors: [28, 30, 29], rest: 29, finished } : c === second ? running : { phase: "pit", finished: null }));
    const lap = { time: 86.9, from: 3, sectors: [28, 30, 28.9], toBeat: [28.1, 30.1, 29], minis: [[], [], []] };
    const opened = await openQuali("en", state(null));
    const { page } = opened;
    const place = page.locator("li .place").first();
    const send = (payload: unknown) => page.evaluate((p) => (window as unknown as FakeWindow).__emit("quali", p), payload);
    await expect.poll(() => place.innerText()).toMatch(/^EXP\s*P\d+$/);
    // Straight away, before the animations are over: the light on the pole lap and the place that pops.
    const played = await page.evaluate((p) => {
      (window as unknown as FakeWindow).__emit("quali", p);
      return new Promise<string[]>((done) =>
        requestAnimationFrame(() => done(document.getAnimations().map((a) => (a.effect as KeyframeEffect).target!.className.replace(/ ?svelte-\S+/, "")))),
      );
    }, state(lap));
    expect(played).toEqual(expect.arrayContaining(["light best", expect.stringMatching(/^place/)]));
    await expect.poll(() => place.innerText()).toMatch(/^P\d+$/);
    expect(await page.locator("li").first().innerText()).toContain("1:26.900");
    await send(withCars((c) => (c === second ? running : { phase: "pit", finished: null })));
    await expect.poll(() => page.locator("li").count()).toBe(1);
    await check(opened);
  });

  it.concurrent("end below the last driver, but not while the window is being placed", async ({ expect }) => {
    const opened = await openQuali("en", withCars((c) => (c === q2.cars[0] ? running : { phase: "pit", finished: null })));
    const { page } = opened;
    await page.locator("li").waitFor();
    const share = () => page.locator(".body").evaluate((e) => e.getBoundingClientRect().height / innerHeight);
    expect(await share()).toBeLessThan(0.5);
    expect(await page.locator("main").evaluate((e) => getComputedStyle(e).backgroundColor)).toBe("rgba(0, 0, 0, 0)");
    await page.mouse.click(20, 15);
    await page.locator(".handle").first().waitFor();
    expect(await page.locator("main").evaluate((e) => getComputedStyle(e).backgroundColor)).not.toBe("rgba(0, 0, 0, 0)");
    await check(opened);
  });
});

describe("the sector overview as a circuit", () => {
  const visible = { overlay_visibility: { sectors: true } };
  const first = (onCircuit.shared.field as { cars: { tla: string; number: string }[] }).cars[0];
  const openMap = async (sectorsDrivers: string, more: object = {}) => {
    const opened = await open("sectors", "en", onCircuit, null, { sectorsView: "circuit", sectorsDrivers, ...more }, visible);
    await opened.page.setViewportSize({ width: 560, height: 440 });
    await opened.page.locator('[data-sector="5"]').waitFor({ state: "attached" });
    return opened;
  };
  const wanted = async (page: Page) =>
    (await page.evaluate(() => (window as unknown as FakeWindow).__calls)).filter((c) => c.command === "set_car_positions").at(-1)?.args;

  it.concurrent.for([
    { drivers: "none", cars: 0, names: [] as string[], asks: false },
    { drivers: "mine", cars: 2, names: [first.tla, "HAM"], asks: true },
    { drivers: "all", cars: 9, names: [first.tla, "HAM"], asks: true },
  ])("shows the flags and the chosen cars ($drivers)", async ({ drivers, cars, names, asks }, { expect }) => {
    const opened = await openMap(drivers);
    const { page } = opened;
    expect(await page.locator("[data-flag]").evaluateAll((all) => all.map((e) => (e as HTMLElement).dataset.flag))).toEqual(["doubleYellow", "slippery"]);
    expect(await page.locator("[data-car]").count()).toBe(cars);
    expect((await page.locator(".name").allTextContents()).map((t) => t.trim()).sort()).toEqual([...names].sort());
    await expect.poll(() => wanted(page)).toEqual({ wanted: asks });
    await check(opened);
  });

  it.concurrent("moves a car when a new position comes in, and stops asking when the window closes", async ({ expect }) => {
    const opened = await openMap("all");
    const { page } = opened;
    const place = () => page.locator(`[data-car="${first.tla}"]`).getAttribute("style");
    const before = await place();
    const positions = onCircuit.shared.positions as { at: number; cars: { number: string; x: number; y: number }[] };
    const next = { at: positions.at + 1000, cars: positions.cars.map((c) => (c.number === first.number ? { ...c, x: 0, y: -5000 } : c)) };
    const send = ({ name, payload }: { name: string; payload: unknown }) => (window as unknown as FakeWindow).__emit(name, payload);
    await page.evaluate(send, { name: "positions", payload: next });
    await expect.poll(place).not.toBe(before);
    expect(await page.locator("svg").getAttribute("style")).toContain("--glide: 1000ms");
    await page.evaluate(send, { name: "overlay-visibility", payload: { label: "sectors", visible: false } });
    await expect.poll(() => wanted(page)).toEqual({ wanted: false });
    await check(opened);
  });

  it.concurrent("has a compass, and turns with the setting of this circuit", async () => {
    const needle = (page: Page) => page.locator(".compass g").getAttribute("transform");
    const north = await openMap("none", { sectorsTurn: { "46": 90 } });
    expect(await north.page.locator(".compass text").innerHTML()).toBe("N");
    expect(await needle(north.page)).toContain("rotate(0)");
    await check(north);
    const turned = await openMap("none", { sectorsTurn: { "1": 90 } });
    expect(await needle(turned.page)).toContain("rotate(90)");
    await check(turned);
  });

  it.concurrent("names the sectors with a flag when their place is not known", async () => {
    const trackShape = { ...(onCircuit.shared.trackShape as object), sectors: [] };
    const unknown = { ...onCircuit, shared: { ...onCircuit.shared, trackShape } };
    const opened = await open("sectors", "en", unknown, null, { sectorsView: "circuit", sectorsDrivers: "mine" }, visible);
    await opened.page.setViewportSize({ width: 560, height: 440 });
    expect(await opened.page.locator(".where").textContent()).toBe("Sector 5, 9");
    expect(await opened.page.locator("[data-flag]").count()).toBe(0);
    await check(opened);
  });

  it.concurrent("falls back to the blocks in a low window and without the shape", async ({ expect }) => {
    const told = (page: Page) =>
      page.evaluate(() => (window as unknown as FakeWindow).__emitted.filter((e) => e.event === "sectors-room").at(-1)?.payload);
    const low = await openMap("mine");
    await low.page.setViewportSize({ width: 560, height: 90 });
    await low.page.locator("ol li").nth(11).waitFor();
    expect(await low.page.locator("svg").count()).toBe(0);
    // The settings hear why, also when they ask later.
    await expect.poll(() => told(low.page)).toEqual({ tooSmall: true });
    await low.page.evaluate(() => {
      const w = window as unknown as FakeWindow;
      w.__emitted.length = 0;
      w.__emit("sectors-room-ask", null);
    });
    await expect.poll(() => told(low.page)).toEqual({ tooSmall: true });
    // The size "Make it larger" gives is enough, with the numbers of all sectors.
    await low.page.setViewportSize(MAP_WINDOW);
    await low.page.locator("svg").first().waitFor();
    await expect.poll(() => told(low.page)).toEqual({ tooSmall: false });
    await check(low);
    const unknown = { ...onCircuit, shared: { ...onCircuit.shared, trackShape: null } };
    const opened = await open("sectors", "en", unknown, null, { sectorsView: "circuit" }, visible);
    await opened.page.locator("ol li").nth(11).waitFor();
    // A larger window would not help here.
    expect(await told(opened.page)).toEqual({ tooSmall: false });
    await check(opened);
  });
});

describe("the phone in the windows on the Mac", () => {
  const door = { interface: "en0", address: "192.168.1.20:10133", qr: "M0 0h1v1h-1z", size: 41 };
  const on = { enabled: true, error: null, phones: 1, addresses: [door, { ...door, interface: "en7", address: "192.168.1.21:10133" }] };

  it.concurrent.each(SUPPORTED_LOCALES)("shows the code once it is on, and can unpair (%s)", async (locale) => {
    const opened = await open("config", locale, race, null, {}, { phone_enable: on, phone_unpair: { ...on, phones: 0 } });
    const { page } = opened;
    await page.locator("#page-phone").click();
    // Off by default, and then nothing to scan.
    expect(await page.locator(".qr").count()).toBe(0);
    await page.locator('[aria-labelledby="ph-title"][role="switch"]').click();
    await page.locator(".qr").waitFor();
    await page.locator("#ph-door").selectOption("en7");
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    await page.locator('[aria-labelledby="ph-help"] button').click();
    const calls = await page.evaluate(() => (window as unknown as FakeWindow).__calls.filter((c) => /^phone_(enable|unpair)/.test(c.command)));
    expect(calls).toEqual([{ command: "phone_enable", args: { on: true } }, { command: "phone_unpair", args: {} }]);
    await check(opened);
  });

  it.concurrent("the Director listens to the phone and tells it what is on", async ({ expect }) => {
    const opened = await open("director", "en", race);
    const { page } = opened;
    const told = () => page.evaluate(() => (window as unknown as FakeWindow).__emitted.filter((e) => e.event === "director-state").at(-1)?.payload);
    await expect.poll(told).toMatchObject({ held: false });
    await page.evaluate(() => (window as unknown as FakeWindow).__emit("director-remote", { hold: true }));
    await page.getByRole("button", { name: "Release" }).waitFor();
    await expect.poll(told).toMatchObject({ held: true });
    await check(opened);
  });
});

describe("My driver as a line over the video", () => {
  const send = (page: Page, name: string, payload: unknown) =>
    page.evaluate(([n, p]) => (window as unknown as FakeWindow).__emit(n as string, p), [name, payload] as const);
  const openLine = async (locale: string, data: Capture, width: number, answers: object = {}) => {
    const opened = await open("driver", locale, data, null, { driverViews: ["line"] }, answers);
    await opened.page.setViewportSize({ width, height: lineHeight(width) });
    await opened.page.locator(".who").waitFor();
    return opened;
  };
  const field = race.shared.field as Field;
  const me = field.cars.find((c) => c.number === "44")!;
  const other = field.cars.find((c) => c.position === me.position - 1)!;
  const tag = ({ number, tla, colour }: { number: string; tla: string; colour: string }) => ({ number, tla, colour });
  const pass = { id: "pass", at: race.at, lap: field.lap, tag: "overtake", text: "", detected: true, drivers: [tag(me), tag(other)], position: other.position };
  const penalty = { utc: "", lap: field.lap, message: "5 SECOND TIME PENALTY FOR CAR 44 (HAM)", kind: "timePenalty", drivers: [tag(me)] };

  it.concurrent("takes the size of a line when it opens as large as a panel", async ({ expect }) => {
    const opened = await open("driver", "en", race, null, { driverViews: ["line"] });
    const sizes = () => opened.page.evaluate(() => (window as unknown as FakeWindow).__calls.filter((c) => c.command === "set_window_bounds").map((c) => c.args));
    await expect.poll(sizes).toMatchObject([{ w: 640, h: lineHeight(640) }]);
    await check(opened);
  });

  it.concurrent.for(SUPPORTED_LOCALES)("shows everything within the window, wide and narrow (%s)", async (locale, { expect }) => {
    for (const width of [LINE_MIN_WIDTH, 330, 400, 560, 640, 900, 1300]) {
      const opened = await openLine(locale, race, width);
      const { page } = opened;
      await send(page, "moments", [...(race.shared.moments as unknown[]), pass]);
      await page.locator(".news").waitFor();
      await page.evaluate(async () => void (await document.fonts.ready));
      const cut = await page.evaluate(() =>
        [...document.querySelectorAll(".bar, .cell, .cell *")]
          .filter((e) => e.scrollWidth > e.clientWidth + 1 && e.clientWidth > 0 && !e.matches(".name"))
          .map((e) => `${e.className}: ${e.textContent}`),
      );
      expect(cut, String(width)).toEqual([]);
      const boxes = await page.locator(".bar").evaluateAll((all) => all.map((b) => b.getBoundingClientRect().bottom <= innerHeight && b.getBoundingClientRect().right <= innerWidth));
      expect(boxes, String(width)).toEqual([true, true]);
      await check(opened);
    }
  });

  it.concurrent("shows an overtake for a moment", async ({ expect }) => {
    const opened = await openLine("en", race, 800);
    const { page } = opened;
    expect(await page.locator(".news").count()).toBe(0);
    await send(page, "moments", [...(race.shared.moments as unknown[]), pass]);
    await page.getByText(`HAM passes ${other.tla} for P${other.position}`).waitFor();
    await page.clock.fastForward(6500);
    await expect.poll(() => page.locator(".news").count()).toBe(0);
    await check(opened);
  });

  it.concurrent("shows a pit stop for as long as it takes, and then what it cost", async ({ expect }) => {
    const opened = await openLine("en", race, 800);
    const { page } = opened;
    const board = race.shared.pits as PitBoard;
    const stop: PitStop = {
      ...tag(me), id: "own", name: me.name, lap: 12, at: race.at, pitLane: null, official: false, stationary: null, compoundBefore: "MEDIUM", ageBefore: 12,
      compoundAfter: "", newAfter: null, positionBefore: 4, positionAfter: null, gapBefore: 10, neutralised: false, stage: "inLane", loss: null, pitLaneStart: false, penalty: null,
    };
    await send(page, "pits", { ...board, stops: [...board.stops, stop], now: race.at + 14_200 });
    await page.getByText("In the pits · 14 s").waitFor();
    await page.getByText(/^rejoins around P\d+/).waitFor();
    await page.clock.fastForward(9000);
    expect(await page.locator(".news").count()).toBe(1);
    await send(page, "pits", { ...board, stops: [...board.stops, { ...stop, stage: "outLap", pitLane: 22.1, official: true }], now: null });
    await page.getByText("22.1 s").waitFor();
    await page.getByText(`P4 → P${me.position}`).waitFor();
    await page.clock.fastForward(6500);
    await expect.poll(() => page.locator(".news").count()).toBe(0);
    await check(opened);
  });

  it.concurrent.each([false, true])("leaves the Safety Car and penalties to the race control window when that is open (%s)", async (racecontrol) => {
    const opened = await openLine("en", race, 800, { overlay_visibility: { driver1: true, racecontrol } });
    const { page } = opened;
    await page.waitForTimeout(100);
    await send(page, "raceControl", penalty);
    if (racecontrol) await page.waitForTimeout(200);
    else await page.getByText("5 s penalty").waitFor();
    expect(await page.locator(".news").count()).toBe(racecontrol ? 0 : 1);
    await page.clock.fastForward(6500);
    await send(page, "field", safetyCar.shared.field);
    await send(page, "pits", safetyCar.shared.pits);
    await send(page, "snapshot", safetyCar.shared.snapshot);
    if (racecontrol) await page.waitForTimeout(200);
    else await page.getByText(/Stop now: P5 → P\d+/).waitFor();
    expect(await page.locator(".news").count()).toBe(racecontrol ? 0 : 1);
    await check(opened);
  });

  // As low as the strip that the TV picture leaves free above its timing tower.
  it.concurrent.for(SUPPORTED_LOCALES)("puts everything on one row in a low window (%s)", async (locale, { expect }) => {
    const far = { ...race, shared: { ...race.shared, field: { ...field, cars: field.cars.map((c) => ({ ...c, position: c.position + 10, tyreAge: 31, gap: c.gap === null ? null : 28.8 })) } } };
    for (const [width, height] of [[LINE_MIN_WIDTH, minSize("driver").height], [400, 26], [526, 26], [640, 27], [900, 27], [900, 40], [1300, 60]]) {
      const opened = await openLine(locale, far, width);
      const { page } = opened;
      await page.setViewportSize({ width, height });
      await page.locator("main.low").waitFor();
      await page.evaluate(async () => void (await document.fonts.ready));
      const cut = () => page.evaluate(() =>
        [...document.querySelectorAll(".bar, .cell, .cell *")]
          .filter((e) => (e.scrollWidth > e.clientWidth + 1 && e.clientWidth > 0 && !e.matches(".name")) || e.getBoundingClientRect().bottom > innerHeight + 1)
          .map((e) => `${e.className}: ${e.textContent}`),
      );
      const size = `${width} x ${height}`;
      expect(await cut(), size).toEqual([]);
      expect((await page.locator("main").innerText()).match(/28\.8 s/g), size).toHaveLength(2);
      await send(page, "moments", [...(race.shared.moments as unknown[]), pass]);
      await page.locator(".news").waitFor();
      expect(await cut(), size).toEqual([]);
      expect(await page.locator(".bar").count(), size).toBe(1);
      await page.clock.fastForward(6500);
      await expect.poll(() => page.locator(".news").count()).toBe(0);
      expect((await page.locator("main").innerText()).match(/28\.8 s/g), size).toHaveLength(2);
      await check(opened);
    }
  });

  it.concurrent("says in a low window that the live timing stands still, instead of old gaps", async ({ expect }) => {
    const opened = await openLine("en", { ...race, shared: { ...race.shared, dataIssues: ["stalled"] } }, LINE_MIN_WIDTH);
    await opened.page.setViewportSize({ width: LINE_MIN_WIDTH, height: minSize("driver").height });
    await expect.poll(async () => (await opened.page.locator("main").innerText()).replace(/\s+/g, " ")).toMatch(/^P\d+ HAM Old data$/);
    await check(opened);
  });

  it.concurrent("can still be locked and dragged when it is as low as it goes", async ({ expect }) => {
    const opened = await openLine("en", race, 526, { placing_state: ["driver1"] });
    const { page } = opened;
    const { height } = minSize("driver");
    await page.setViewportSize({ width: 526, height });
    const done = page.getByRole("button", { name: "Done" });
    const box = (await done.boundingBox())!;
    expect(box.y).toBeGreaterThanOrEqual(0);
    expect(box.y + box.height).toBeLessThanOrEqual(height);
    // Left of the button, halfway up: no handle there, so the window itself moves.
    expect(await page.evaluate((y) => document.elementFromPoint(60, y)?.closest(".handle") ?? null, height / 2)).toBeNull();
    await done.click();
    await expect.poll(() => page.locator(".handle").count()).toBe(0);
    await check(opened);
  });

  it.concurrent("is chosen per window, which then stays on top and can be placed", async ({ expect }) => {
    const opened = await open("config", "en", race, null, {}, { overlay_visibility: { driver1: true }, on_top_state: { driver1: false }, set_on_top: null });
    const { page } = opened;
    await page.locator("#tile-driver .pick").click();
    await page.getByLabel("Show as: My driver 1").selectOption("line");
    const calls = (command: string) => page.evaluate((name) => (window as unknown as FakeWindow).__calls.filter((c) => c.command === name).map((c) => c.args), command);
    await expect.poll(() => calls("set_placing")).toEqual([{ label: "driver1", placing: true }]);
    expect(await calls("set_on_top")).toEqual([{ label: "driver1", on: true }]);
    expect(await page.evaluate(() => JSON.parse(localStorage.getItem("companion.settings")!).driverViews)).toEqual(["line", "panel", "panel", "panel"]);
    await check(opened);
  });
});

describe("clicking a driver", () => {
  const emit = (page: Page, number: string | null) => page.evaluate((n) => (window as unknown as FakeWindow).__emit("clicked", n), number);
  const clicks = (page: Page) => page.evaluate(() => (window as unknown as FakeWindow).__calls.filter((c) => c.command === "click_driver").map((c) => c.args));

  it.concurrent.each(["battles", "tyres"])("a name tells the core, and does not unlock the window (%s)", async (name) => {
    const opened = await open(name, "en", race);
    const { page } = opened;
    const lec = page.getByText("LEC", { exact: true });
    await lec.click();
    expect(await clicks(page)).toEqual([{ number: "16" }]);
    await lec.press("Enter");
    expect(await clicks(page)).toHaveLength(2);
    expect(await page.evaluate(() => (window as unknown as FakeWindow).__calls.filter((c) => c.command === "set_placing"))).toEqual([]);
    await check(opened);
  });

  it.concurrent("lights up his row, and only his name in a row about others", async ({ expect }) => {
    const opened = await open("tyres", "en", race);
    const { page } = opened;
    await page.getByText("LEC", { exact: true }).waitFor();
    await emit(page, "16");
    await expect.poll(() => page.locator("tr[data-clicked-row]").allInnerTexts()).toEqual([expect.stringContaining("LEC")]);
    await emit(page, null);
    await expect.poll(() => page.locator("[data-clicked-row], [data-clicked]").count()).toBe(0);
    await check(opened);
    const battles = await open("battles", "en", race);
    await battles.page.getByText("LEC", { exact: true }).waitFor();
    await emit(battles.page, "16");
    await expect.poll(() => battles.page.locator("[data-clicked]").allInnerTexts()).toEqual(["LEC"]);
    expect(await battles.page.locator("[data-clicked-row]").count()).toBe(0);
    await check(battles);
  });

  it.concurrent("My driver shows him until you go back", async () => {
    const opened = await open("driver", "en", race);
    const { page } = opened;
    await page.getByText("Lewis Hamilton").waitFor();
    await emit(page, "16");
    await page.getByText("Charles Leclerc").waitFor();
    await page.getByRole("button", { name: "Back to my driver" }).click();
    expect(await clicks(page)).toEqual([{ number: "16" }]);
    await emit(page, null);
    await page.getByText("Lewis Hamilton").waitFor();
    await check(opened);
  });

  it.concurrent("Strategy: a click on the name also chooses him there, once", async () => {
    const opened = await open("pits", "en", race);
    const { page } = opened;
    await page.getByRole("button", { name: "Strategy" }).click();
    await page.locator("button[data-driver='16']").click();
    expect(await clicks(page)).toEqual([{ number: "16" }]);
    await page.getByRole("heading", { name: /LEC/ }).waitFor();
    await check(opened);
  });
});

describe("the configuration window", () => {
  const setups = [
    { name: "Beamer", session: "race", windows: ["racecontrol", "driver1"], players: [], screensMatch: true },
    { name: "Laptop", session: null, windows: ["tyres"], players: ["F1 LIVE", "VER"], screensMatch: true },
  ];
  const answers = {
    overlay_visibility: { racecontrol: true, driver1: true },
    placing_state: ["racecontrol"],
    setups_state: setups,
    open_setup: null,
    arrange_players: ["VER"],
    save_setup: null,
    delete_setup: null,
    set_overlay_visible: null,
    set_placing: null,
    set_on_top: null,
    sync_now: null,
  };
  const hue = { bridge: { name: "Hue Bridge", model: "BSB002", address: "192.168.1.20" }, error: null, showing: null };
  const rooms = [
    { id: "g1", name: "Living room", zone: false, scenes: [{ id: "s1", name: "Relax", smart: false }, { id: "s2", name: "Natural light", smart: true }] },
    { id: "g2", name: "Beamer", zone: true, scenes: [] },
  ];
  const openConfig = async (more: object = {}) => {
    const opened = await open("config", "en", race, null, {}, { ...answers, ...more });
    await opened.page.locator("#tile-racecontrol").waitFor();
    return opened;
  };
  /** Opens a page above the windows in the sidebar. */
  const go = (page: Page, name: string) => page.locator(`#page-${name}`).click();
  /** What the clicks in `work` send to the core, without the reading that follows. */
  async function sent(page: Page, work: () => Promise<unknown>) {
    const calls = () => page.evaluate(() => (window as unknown as FakeWindow).__calls);
    const reading = ["overlay_visibility", "placing_state", "on_top_state", "setups_state"];
    await page.waitForTimeout(200);
    const before = (await calls()).length;
    await work();
    await page.waitForTimeout(200);
    return (await calls()).slice(before).filter((c) => !reading.includes(c.command)).map((c) => [c.command, c.args]);
  }

  it.concurrent("opens the setup for this session by itself, once", async () => {
    const opened = await openConfig();
    const { page } = opened;
    await page.getByText("“Beamer” was shown automatically").waitFor();
    const all = await page.evaluate(() => (window as unknown as FakeWindow).__calls);
    expect(all.filter((c) => c.command === "open_setup")).toEqual([{ command: "open_setup", args: { name: "Beamer" } }]);
    await check(opened);
  });

  it.concurrent("opens, closes and moves windows", async () => {
    const opened = await openConfig();
    const { page } = opened;
    const row = (name: string) => page.locator(`#tile-${name}`).getByRole("switch");
    expect(await sent(page, () => row("tyres").click())).toEqual([["set_overlay_visible", { label: "tyres", visible: true }]]);
    expect(await sent(page, () => row("racecontrol").click())).toEqual([["set_overlay_visible", { label: "racecontrol", visible: false }]]);
    expect(await sent(page, () => row("driver").click())).toEqual([["set_overlay_visible", { label: "driver1", visible: false }]]);
    expect(await sent(page, () => page.getByRole("button", { name: "Hide all" }).click())).toEqual([
      ["set_overlay_visible", { label: "racecontrol", visible: false }],
      ["set_overlay_visible", { label: "driver1", visible: false }],
    ]);
    // The list follows the session: in a race, "show" leaves the windows for qualifying alone.
    const race = await sent(page, () => page.getByRole("button", { name: "Show these 12" }).click());
    expect(race).toHaveLength(10);
    expect(JSON.stringify(race)).not.toContain("quali");
    // Only one driver is chosen, and that window is open already.
    await page.getByRole("button", { name: "All", exact: true }).click();
    const shown = await sent(page, () => page.getByRole("button", { name: "Show all" }).click());
    expect(shown).toHaveLength(14);
    expect(JSON.stringify(shown)).not.toContain("driver");
    expect(await sent(page, () => page.locator("header").getByRole("switch").click())).toEqual([["set_on_top", { label: "config", on: false }]]);
    await go(page, "sync");
    expect(await sent(page, () => page.getByRole("button", { name: "Sync now" }).click())).toEqual([["sync_now", {}]]);
    await check(opened);
  });

  it.concurrent("saves and deletes setups", async () => {
    const opened = await openConfig();
    const { page } = opened;
    await go(page, "setup");
    const list = page.locator(".setups select").first();
    await list.selectOption("Laptop");
    expect(await sent(page, () => page.getByRole("button", { name: "Show these windows" }).click())).toEqual([
      ["open_setup", { name: "Laptop" }],
      ["arrange_players", { name: "Laptop" }],
    ]);
    await page.getByText("MultiViewer could not show: VER.").waitFor();
    await page.getByRole("button", { name: "Save as…" }).click();
    await page.locator("#setup-name").fill(" Office ");
    expect(await sent(page, () => page.keyboard.press("Enter"))).toEqual([["save_setup", { name: "Office", session: null, players: true }]]);
    await list.selectOption("Laptop");
    await page.getByRole("button", { name: "Delete" }).click();
    expect(await sent(page, () => page.locator(".setups .danger").click())).toEqual([["delete_setup", { name: "Laptop" }]]);
    await check(opened);
  });

  it.concurrent("starts MultiViewer once, and only if it is not running", async () => {
    const starts = (page: Page) => page.evaluate(() => (window as unknown as FakeWindow).__calls.filter((c) => c.command === "start_multiviewer").length);
    const say = (page: Page, connection: object) => page.evaluate((payload) => (window as unknown as FakeWindow).__emit("connection", payload), connection);
    const away = { ...race, shared: { ...race.shared, connection: { kind: "disconnected", reason: "refused" } } };
    const opened = await open("config", "en", away, null, {}, { ...answers, start_multiviewer: null });
    const { page } = opened;
    await page.getByText("MultiViewer is starting…").waitFor();
    const asked = (page: Page) => page.evaluate(() => (window as unknown as FakeWindow).__calls.find((c) => c.command === "start_multiviewer")?.args);
    expect(await asked(page)).toMatchObject({ live: true });
    // It installs an update first.
    await page.clock.fastForward(31_000);
    await page.getByText("may be installing an update").waitFor();
    await say(page, { kind: "waitingForSession" });
    await page.getByText("No session open").waitFor();
    // You close it: it stays closed, with a button to start it again.
    await say(page, { kind: "disconnected", reason: "refused" });
    expect(await starts(page)).toBe(1);
    await page.evaluate(() => ((window as unknown as FakeWindow).__answers.start_multiviewer = { fails: "notFound" }));
    await page.getByRole("button", { name: "Start MultiViewer" }).click();
    await page.getByText("could not find MultiViewer").waitFor();
    expect(await starts(page)).toBe(2);
    await check(opened);

    const off = await open("config", "en", away, null, { startMultiViewer: false }, answers);
    await off.page.getByRole("button", { name: "Start MultiViewer" }).waitFor();
    expect(await starts(off.page)).toBe(0);
    await check(off);
    const withoutLive = await open("config", "en", away, null, { openLiveSession: false }, { ...answers, start_multiviewer: null });
    await withoutLive.page.getByText("MultiViewer is starting…").waitFor();
    expect(await asked(withoutLive.page)).toMatchObject({ live: false });
    await check(withoutLive);
    const running = await openConfig();
    expect(await starts(running.page)).toBe(0);
    await check(running);
  });

  it.concurrent("shows every choice for the session in full", async () => {
    for (const locale of SUPPORTED_LOCALES) {
      const opened = await open("config", locale, race, null, {}, answers);
      const { page } = opened;
      await go(page, "setup");
      await page.locator(".setups .group .ghost").first().click();
      for (const width of [420, 1100]) {
        await page.setViewportSize({ width, height: 900 });
        const cut = await page.locator(".session-select select").evaluate((select: HTMLSelectElement) => {
          const style = getComputedStyle(select);
          const pen = document.createElement("canvas").getContext("2d")!;
          pen.font = style.font;
          const room = select.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
          return [...select.options].map((o) => o.text).filter((text) => pen.measureText(text).width > room + 1);
        });
        expect(cut, `${locale}, ${width} wide`).toEqual([]);
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), locale).toBe(true);
      }
      await check(opened);
    }
  });

  it.concurrent("puts MultiViewer's video windows in place as soon as a video is open", async () => {
    const opened = await openConfig({ arrange_players: { fails: "noPlayers" } });
    const { page } = opened;
    const videos = (titles: string[]) => page.evaluate((payload) => (window as unknown as FakeWindow).__emit("sync", payload), { ...sync, titles });
    await go(page, "setup");
    await videos([]);
    await page.locator(".setups select").first().selectOption("Laptop");
    await page.getByRole("button", { name: "Show these windows" }).click();
    const waits = page.getByText("Open a video in MultiViewer");
    await waits.waitFor();
    await page.evaluate(() => ((window as unknown as FakeWindow).__answers.arrange_players = []));
    await videos(["F1 LIVE"]);
    await waits.waitFor({ state: "detached" });
    await check(opened);
  });

  it.concurrent("keeps changed settings, within their limits", async () => {
    const opened = await openConfig();
    const { page } = opened;
    const saved = () => page.evaluate(() => JSON.parse(localStorage.getItem("companion.settings")!));
    await page.locator("#tile-pits .pick").click();
    await page.getByRole("spinbutton", { name: "Pit loss if the circuit is unknown" }).fill("999");
    await page.keyboard.press("Tab");
    expect((await saved()).pitLoss).toBe(40);
    const pitLoss = page.getByRole("spinbutton", { name: "Pit loss if the circuit is unknown" });
    expect(await pitLoss.inputValue()).toBe("40");
    // Not a number: nothing changes, and the box shows the value again.
    await pitLoss.fill("abc");
    await page.keyboard.press("Tab");
    expect(await pitLoss.inputValue()).toBe("40");
    await pitLoss.press("ArrowDown");
    expect((await saved()).pitLoss).toBe(39.5);
    await page.locator("#tile-driver .pick").click();
    await page.locator("#details select").nth(2).selectOption("16");
    expect((await saved()).drivers).toEqual(["44", "16", "", ""]);
    await page.getByRole("button", { name: "Dark" }).click();
    expect((await saved()).appearance).toBe("dark");
    await check(opened);
  });

  it.concurrent("lists what is useful in the session, and whatever is open", async ({ expect }) => {
    const opened = await openConfig({ overlay_visibility: { quali: true }, setups_state: [] });
    const { page } = opened;
    await page.locator("#tile-pits").waitFor();
    expect(await page.locator("#tile-potential").count()).toBe(0);
    // Open, but for qualifying: still there to close, and it says why it stands out.
    expect(await page.locator("#tile-quali").innerText()).toContain("not useful in the chosen session");
    await page.getByRole("button", { name: "Practice", exact: true }).click();
    await expect.poll(() => page.locator("#tile-pits").count()).toBe(0);
    await page.locator("#tile-potential").waitFor();
    // No setup is marked for this race: the sidebar points to the page that explains it.
    await page.locator("#page-setup .warn").waitFor();
    await check(opened);
  });

  it.concurrent("sets the shared text size on a page of its own", async () => {
    const opened = await openConfig();
    const { page } = opened;
    const saved = () => page.evaluate(() => JSON.parse(localStorage.getItem("companion.settings") ?? "{}"));
    await page.locator("#tile-pits .pick").click();
    expect(await page.locator("#details").getByRole("spinbutton", { name: /text size/i }).count()).toBe(0);
    await page.getByRole("button", { name: "Change it for all windows" }).click();
    await page.getByRole("spinbutton", { name: "Fixed text size" }).fill("15");
    await page.keyboard.press("Tab");
    expect((await saved()).textSize).toBe(15);
    expect(await page.locator("#page-text").innerText()).toContain("15 px");
    await check(opened);
  });

  it.concurrent("lets you choose your own fonts, and go back", async ({ expect }) => {
    const font = { name: "Mine", data: fontFile("lexend-exa", 400) };
    const opened = await openConfig({ open_font: font, save_font: null });
    const { page } = opened;
    await go(page, "text");
    const digits = page.getByRole("group", { name: "Digits" });
    await digits.getByText("Inter (default)").waitFor();
    expect(await digits.getByRole("button", { name: "Back to default" }).isDisabled()).toBe(true);
    expect(await sent(page, () => digits.getByRole("button", { name: "Choose a file" }).click())).toContainEqual(["save_font", { role: "digits", font }]);
    // The core saves it and tells every window.
    await changeFonts(page, { digits: font });
    await digits.getByText("Mine").waitFor();
    await digits.getByText("not every digit is equally wide").waitFor();
    expect(await sent(page, () => page.getByRole("button", { name: "All fonts back to default" }).click())).toEqual([["save_font", { role: "digits", font: null }]]);
    await changeFonts(page, {});
    await digits.getByText("Inter (default)").waitFor();
    expect(await digits.getByText("not every digit is equally wide").count()).toBe(0);
    await check(opened);
  });

  it.concurrent("keeps the font there was when a file cannot be used", async ({ expect }) => {
    for (const [answer, says] of [
      [{ name: "Broken", data: btoa("\0\x01\0\0nothing") }, "not a font Companion can use"],
      [{ fails: "notFont" }, "not a font Companion can use"],
      [{ fails: "tooLarge" }, "larger than 5 MB"],
    ] as const) {
      const opened = await openConfig({ open_font: answer, save_font: null });
      const { page } = opened;
      await go(page, "text");
      const calls = await sent(page, () => page.getByRole("group", { name: "Other text" }).getByRole("button", { name: "Choose a file" }).click());
      expect(calls.map(([command]) => command)).toEqual(["open_font"]);
      await page.getByText(says).waitFor();
      expect(opened.problems.splice(0).filter((p) => !/font|OTS/i.test(p))).toEqual([]);
      await check(opened);
    }
  });

  it.concurrent("shows the list or a page in a narrow window, without sideways scrolling", async ({ expect }) => {
    for (const locale of SUPPORTED_LOCALES) {
      const opened = await open("config", locale, race, null, {}, { ...answers, lights_status: hue, lights_rooms: rooms });
      const { page } = opened;
      await page.setViewportSize({ width: 420, height: 800 });
      const fits = () => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
      expect(await page.locator("#details").isVisible()).toBe(false);
      expect(await fits(), `${locale} list`).toBe(true);
      for (const id of ["page-setup", "page-sync", "page-text", "page-lights", "tile-driver", "tile-pits"]) {
        await page.locator(id.startsWith("tile") ? `#${id} .pick` : `#${id}`).click();
        expect(await page.locator("#tile-crash").isVisible()).toBe(false);
        expect(await fits(), `${locale} ${id}`).toBe(true);
        await page.locator(".to-list").click();
        await page.locator("#tile-crash").waitFor();
      }
      await check(opened);
    }
  });

  it.concurrent("lets the sector overview be a circuit, with drivers", async () => {
    const opened = await openConfig();
    const { page } = opened;
    const saved = () => page.evaluate(() => JSON.parse(localStorage.getItem("companion.settings") ?? "{}"));
    await page.locator("#tile-sectors .pick").click();
    expect(await page.getByLabel("Drivers on the circuit").count()).toBe(0);
    await page.getByLabel("Show sectors as").selectOption("circuit");
    await page.getByLabel("Drivers on the circuit").selectOption("all");
    expect(await saved()).toMatchObject({ sectorsView: "circuit", sectorsDrivers: "all" });
    await check(opened);
  });

  it.concurrent("brings a window to this screen, also a driver window", async ({ expect }) => {
    const opened = await open("config", "en", onCircuit, null, {}, { ...answers, overlay_visibility: { sectors: true, driver1: true } });
    const { page } = opened;
    await page.locator("#tile-sectors .pick").click();
    await page.getByRole("button", { name: "Bring here" }).click();
    await page.locator("#tile-driver .pick").click();
    await page.getByRole("button", { name: "Bring here: My driver 1" }).click();
    const calls = await page.evaluate(() => (window as unknown as FakeWindow).__calls.filter((c) => c.command === "bring_window_here"));
    expect(calls.map((c) => c.args)).toEqual([{ label: "sectors" }, { label: "driver1" }]);
    await check(opened);
  });

  it.concurrent("says that the sector overview is too small for the circuit, and enlarges it", async ({ expect }) => {
    const opened = await open("config", "en", onCircuit, null, { sectorsView: "circuit" }, { ...answers, overlay_visibility: { sectors: true } });
    const { page } = opened;
    const room = (tooSmall: boolean) => page.evaluate((small) => (window as unknown as FakeWindow).__emit("sectors-room", { tooSmall: small }), tooSmall);
    await page.locator("#tile-sectors .pick").click();
    const button = page.getByRole("button", { name: "Make it larger" });
    expect(await button.count()).toBe(0);
    await expect.poll(() => room(true)).toBeGreaterThan(0);
    await button.click();
    const calls = await page.evaluate(() => (window as unknown as FakeWindow).__calls.filter((c) => ["grow_window", "set_placing"].includes(c.command)));
    expect(calls).toEqual([
      { command: "grow_window", args: { label: "sectors", w: 360, h: 300 } },
      { command: "set_placing", args: { label: "sectors", placing: true } },
    ]);
    await room(false);
    await expect.poll(() => button.count()).toBe(0);
    await check(opened);
  });

  it.concurrent("turns the circuit of this session, by hand or to the official map", async () => {
    const opened = await open("config", "en", onCircuit, null, { sectorsView: "circuit" }, answers);
    const { page } = opened;
    const saved = () => page.evaluate(() => JSON.parse(localStorage.getItem("companion.settings") ?? "{}").sectorsTurn);
    await page.locator("#tile-sectors .pick").click();
    await page.getByRole("spinbutton", { name: /Turn the map/ }).fill("35");
    await page.keyboard.press("Tab");
    expect(await saved()).toEqual({ "1": 35 });
    await page.getByRole("button", { name: "Official map" }).click();
    expect(await saved()).toEqual({ "1": -49 });
    await page.getByRole("button", { name: "North at the top" }).click();
    expect(await saved()).toEqual({});
    await check(opened);
  });

  it.concurrent("shows the problem report in full, and copies exactly that", async ({ expect }) => {
    const log = '=== 2026-12-10 16:27:43 UTC (computer) step +10 s\n  ERROR: no route to 192.168.1.20 for /Users/jan\n  screens: "Holiday of Jan"\n';
    const report = { macOs: "26.1 (25B78)", processor: "aarch64", logs: { crash: "", jumps: log, laptimer: "" } };
    const setups_state = [{ name: "Beamer of Jan", session: "race", windows: ["pits"], screensMatch: true }];
    for (const locale of SUPPORTED_LOCALES) {
      const opened = await open("config", locale, race, null, {}, { ...answers, setups_state, lights_status: hue, problem_report_data: report });
      const { page, context } = opened;
      // The smallest size of the settings window.
      await page.setViewportSize({ width: 420, height: 420 });
      await context.grantPermissions(["clipboard-read", "clipboard-write"]);
      await page.locator("footer .link").last().click();
      const part = page.locator("#about-report");
      expect(await part.locator("pre").count()).toBe(0);
      const before = await page.evaluate(() => (window as unknown as FakeWindow).__calls.filter((c) => c.command === "problem_report_data").length);
      expect(before, "reads the logs only when asked").toBe(0);
      // The heading must not end up under the bar, which takes several lines here.
      await page.locator(".subpage nav button").nth(1).click();
      const under = () => page.evaluate(() => document.querySelector("#about-report h2")!.getBoundingClientRect().top - document.querySelector(".subpage .bar")!.getBoundingClientRect().bottom);
      await expect.poll(async () => Math.abs((await under()) - 25) < 12, { message: `${locale} heading` }).toBe(true);
      await part.getByRole("button").click();
      const shown = (await part.locator("pre").textContent())!;
      for (const text of ["26.1 (25B78)", "Session: race", "Setups: 1", "Hue Bridge: paired", "step +10 s"]) expect(shown).toContain(text);
      expect(shown).not.toMatch(/Jan|192\.168/i);
      await part.getByRole("button").first().click();
      await expect.poll(() => part.getByRole("status").innerText()).toContain("✓");
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(shown);
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), locale).toBe(true);
      await check(opened);
    }
  });

  it.concurrent("uses the width of a wide window in About", async ({ expect }) => {
    const opened = await openConfig();
    const { page } = opened;
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.locator("footer .link").last().click();
    const rights = (selector: string) => page.locator(selector).evaluateAll((all) => all.map((e) => Math.round(e.getBoundingClientRect().right)));
    const [text] = await rights("#about-report p");
    const [card] = await rights("#about-report");
    expect(card - text).toBeLessThan(30);
    for (const list of ["#about-summary li", "#about-security .checks li", ".slot"]) expect(new Set(await rights(list)).size, list).toBe(2);
    await check(opened);
  });

  it.concurrent("selects the problem report when copying is refused", async ({ expect }) => {
    // No answer from the core either: the rest of the report is still there.
    const opened = await openConfig({ problem_report_data: null });
    const { page } = opened;
    await page.evaluate(() => {
      Object.defineProperty(navigator, "clipboard", { value: undefined });
      document.execCommand = () => false;
    });
    await page.locator("footer .link").last().click();
    await page.getByRole("button", { name: "Make the report" }).click();
    await page.getByRole("button", { name: "Copy the report" }).click();
    await page.getByText("press Cmd+C").waitFor();
    expect(await page.evaluate(() => getSelection()!.toString())).toContain("(could not be read)");
    await check(opened);
  });

  it.concurrent("changes the menu bar along with the language", async ({ expect }) => {
    const opened = await openConfig();
    const { page } = opened;
    const quit = () =>
      page.evaluate(() => {
        const calls = (window as unknown as FakeWindow).__calls.filter((c) => c.command === "set_menu_texts");
        return (calls.at(-1)?.args as { texts: Record<string, string> } | undefined)?.texts.quit;
      });
    await expect.poll(quit).toBe("Quit {app}");
    await page.locator("select").first().selectOption("de");
    await expect.poll(quit).toBe("{app} beenden");
    // Decimals have a point in every language, and typing a comma works.
    await page.locator("#tile-battles .pick").click();
    await page.locator("#details summary").click();
    const gap = page.getByRole("spinbutton", { name: "„Jetzt“" });
    await gap.fill("1,5");
    await page.keyboard.press("Tab");
    expect(await gap.inputValue()).toBe("1.5");
    await check(opened);
  });

  it.concurrent("finds a Hue Bridge and pairs with it", async ({ expect }) => {
    const opened = await openConfig({ lights_find: [{ id: "a", address: "192.168.1.20" }], lights_pair: hue, lights_rooms: rooms });
    const { page } = opened;
    await go(page, "lights");
    expect(await page.getByRole("switch", { name: "Lights (Philips Hue)" }).isDisabled()).toBe(true);
    expect(await page.locator("#lv-rules").count()).toBe(0);
    await page.getByRole("button", { name: "Find my Bridge" }).click();
    expect(await sent(page, () => page.getByRole("button", { name: "Pair with 192.168.1.20" }).click())).toEqual([
      ["lights_pair", { address: "192.168.1.20" }],
      ["lights_rooms", {}],
    ]);
    await page.locator("#lv-group").waitFor();
    await check(opened);
  });

  it.concurrent("sets the room, the scene to go back to and the light per situation", async ({ expect }) => {
    const opened = await openConfig({ lights_status: hue, lights_rooms: rooms, lights_preview: null });
    const { page } = opened;
    const saved = () => page.evaluate(() => JSON.parse(localStorage.getItem("companion.settings") ?? "{}").lights);
    const config = async (work: () => Promise<unknown>) => (await sent(page, work)).filter(([c]) => c === "set_lights_config").at(-1)?.[1] as { config: Record<string, unknown> };
    await page.locator("#page-lights", { hasText: "Not set up" }).waitFor();
    await go(page, "lights");
    await page.locator("#lv-group").selectOption("Living room");
    await page.locator("#lv-base").selectOption("Relax");
    const { config: on } = await config(() => page.getByRole("switch", { name: "Lights (Philips Hue)" }).click());
    expect(on).toMatchObject({ enabled: true, group: "g1", base: { kind: "scene", id: "s1", smart: false } });

    const red = page.locator("tr", { has: page.locator("#lv-red") });
    await red.locator(".hex").fill("AA0000");
    await red.getByRole("spinbutton").fill("65");
    await red.locator("select").selectOption("A set time");
    await red.getByRole("spinbutton").nth(1).fill("12");
    await page.keyboard.press("Tab");
    expect((await saved()).rules.red).toEqual({ on: true, colour: "#aa0000", brightness: 65, hold: false, seconds: 12 });
    // Something that is no colour goes back to what it was.
    await red.locator(".hex").fill("blood");
    await page.keyboard.press("Tab");
    expect(await red.locator(".hex").inputValue()).toBe("#aa0000");
    // A moment has a length, but cannot last.
    expect(await page.locator("tr", { has: page.locator("#lv-green") }).locator("select").count()).toBe(0);
    expect(await sent(page, () => page.getByRole("button", { name: "Try: Red flag" }).click())).toEqual([["lights_preview", { situation: "red" }]]);
    expect(await sent(page, () => page.getByRole("button", { name: "Turn on now" }).click())).toEqual([["lights_preview", { situation: null }]]);

    // Another room has other scenes: choose again before the lights do anything.
    await page.locator("#lv-group").selectOption("Beamer");
    expect(await saved()).toMatchObject({ enabled: false, group: "g2", base: null });
    await check(opened);
  });

  it.concurrent("says in every language how the lights are doing", async ({ expect }) => {
    for (const locale of SUPPORTED_LOCALES) {
      const lights = { enabled: true, group: "g1", base: { kind: "scene", id: "gone", smart: false } };
      const opened = await open("config", locale, race, null, { lights }, { ...answers, lights_status: hue, lights_rooms: rooms });
      const { page } = opened;
      const send = (payload: unknown) => page.evaluate((p) => (window as unknown as FakeWindow).__emit("lights", p), payload);
      await expect.poll(() => send({ ...hue, showing: "red" })).toBeGreaterThan(0);
      await go(page, "lights");
      await page.locator(".view .say.ok").waitFor();
      await send({ ...hue, error: "unreachable" });
      await page.locator("#page-lights .warn").waitFor();
      await page.locator(".view .say.warn").waitFor();
      // The scene was removed in the Hue app: it says so instead of showing nothing.
      await expect.poll(() => page.locator("#lv-base").inputValue()).toBe("gone");
      await check(opened);
    }
  });

  it.concurrent("explains the director, with its switches", async () => {
    const opened = await openConfig();
    const { page } = opened;
    const saved = () => page.evaluate(() => JSON.parse(localStorage.getItem("companion.settings") ?? "{}"));
    await page.locator("#tile-director .pick").click();
    await page.getByRole("button", { name: /View and change/ }).click();
    await page.getByRole("heading", { name: "How the director works" }).waitFor();
    expect(await page.locator("main").innerText()).toContain("Lights out and restarts");
    await page.getByRole("switch", { name: "First car on intermediates or wets" }).click();
    expect((await saved()).directorTriggers.rain).toBe(false);
    await page.getByRole("button", { name: "Back to settings" }).click();
    await page.locator("#tile-tyres").waitFor();
    await check(opened);
  });

  it.concurrent("keeps the director waiting while its onboard is on another desktop", async ({ expect }) => {
    const opened = await open("director", "en", race, null, {}, { director_screens: [{ id: "4", tla: "VER", director: true, onScreen: false }] });
    const { page } = opened;
    await page.getByText("Waiting: the onboard is on a desktop you cannot see now").waitFor();
    await page.waitForTimeout(2500);
    expect(await page.evaluate(() => (window as unknown as FakeWindow).__calls.filter((c) => c.command === "director_cut"))).toEqual([]);
    expect(await page.getByRole("button", { name: "Next", exact: true }).isDisabled()).toBe(true);
    await check(opened);
  });

  it.concurrent("keeps everything as it was when a backup cannot be put back", async ({ expect }) => {
    const text = JSON.stringify({ app: "companion-for-multiviewer", format: 1, storage: { "companion.locale": "nl", "companion.settings": '{"textSize":20}' }, files: {} });
    const kept = (page: Page) => page.evaluate(() => [localStorage.getItem("companion.locale"), localStorage.getItem("companion.settings")]);
    for (const [fails, says] of [["zoom.json: disk full", "Nothing was changed. (zoom.json: disk full)"], ["halfRestored", "some of the old ones could not be put back"]]) {
      const opened = await openConfig({ open_backup: { name: "Old.json", text }, apply_backup: { fails } });
      const { page } = opened;
      const before = await kept(page);
      await page.evaluate(() => (window as unknown as FakeWindow).__emit("import-settings", null));
      await page.getByRole("button", { name: "Replace settings" }).click();
      await page.getByText(says).waitFor();
      expect(await kept(page)).toEqual(before);
      await check(opened);
    }
  });

  it.concurrent("follows the app menu, also while another view is open", async ({ expect }) => {
    const opened = await openConfig({ open_backup: null });
    const { page } = opened;
    const menu = (event: string, payload: unknown = null) =>
      page.evaluate(({ event, payload }) => (window as unknown as FakeWindow).__emit(event, payload), { event, payload });
    await expect.poll(() => menu("show-about")).toBe(1);
    await page.getByRole("heading", { name: "About" }).first().waitFor();
    await menu("show-shortcuts");
    await menu("shortcut", { action: "away", state: "failed", error: "noPlayers" });
    expect(await page.locator("main").innerText()).toContain("no MultiViewer screen is open");
    expect(await sent(page, () => menu("import-settings"))).toContainEqual(["open_backup", { filter: "Companion settings" }]);
    await page.locator("#tile-tyres").waitFor();
    await check(opened);
  });
});

describe("your own fonts", () => {
  const width = (page: Page) => page.locator(".name").first().evaluate((name) => name.getBoundingClientRect().width);

  it.concurrent("are in an overlay window from the start, and follow a change", async ({ expect }) => {
    const opened = await open("racecontrol", "en", flags, null, {}, { own_fonts: { names: { name: "Mine", data: fontFile("lexend", 400) } } });
    const { page } = opened;
    const mine = () => page.evaluate(() => [...document.fonts].filter((f) => f.family.includes("Own")).map((f) => `${f.family.replaceAll('"', "")} ${f.status}`));
    await expect.poll(mine).toEqual(["Own names loaded"]);
    await changeFonts(page, { digits: { name: "Other", data: fontFile("unbounded", 700) }, text: { name: "Damaged", data: "AAAA" } });
    await expect.poll(mine).toEqual(["Own digits loaded"]);
    await changeFonts(page, {});
    await expect.poll(mine).toEqual([]);
    opened.problems.splice(0);
    await check(opened);
  });

  it.concurrent("change what you see", async ({ expect }) => {
    const opened = await open("tyres", "en", race);
    const { page } = opened;
    await page.getByText("HAM").first().waitFor();
    await page.evaluate(() => document.fonts.ready);
    const before = await width(page);
    await changeFonts(page, { names: { name: "Narrow", data: fontFile("inter", 400) } });
    await expect.poll(() => width(page)).not.toBe(before);
    await changeFonts(page, {});
    await expect.poll(() => width(page)).toBe(before);
    await check(opened);
  });
});

/** Sizes under 11 px of text that can be seen, as "9.8 px: Slippery". */
const tooSmall = (page: Page) =>
  page.evaluate(() => {
    const found = new Set<string>();
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const text = node.textContent!.trim();
      const parent = node.parentElement!;
      if (!text || !parent.checkVisibility({ visibilityProperty: true })) continue;
      const px = parseFloat(getComputedStyle(parent).fontSize);
      if (px < 10.99) found.add(`${px.toFixed(1)} px: ${text}`);
    }
    return [...found];
  });

/** Opens a window with its data, also when it only reacts to something new. */
async function openWithData(name: string, locale = "en"): Promise<Opened> {
  const screen = SCREENS[name];
  const opened = await open(name, locale, screen.data, screen.away);
  const send = ({ name, payload }: { name: string; payload: unknown }) => (window as unknown as FakeWindow).__emit(name, payload);
  while (screen.event && !(await opened.page.evaluate(send, screen.event))) await opened.page.waitForTimeout(50);
  for (const text of screen.shows) await opened.page.getByText(text).filter({ visible: true }).first().waitFor({ timeout: 5000 });
  return opened;
}

describe("digits of equal width", () => {
  it.concurrent.each(Object.keys(SCREENS))("in %s", async (name) => {
    const opened = await openWithData(name);
    expect(await opened.page.evaluate(digitWidths)).toEqual([1, 1, 1, 1]);
    await check(opened);
  });
});

describe("text of at least 11 px", () => {
  // Where the user made the text grow with the window, a small window has smaller text: only their usual size counts.
  const GROWS = ["racecontrol", "sectors"];

  it.concurrent.each(Object.keys(SCREENS).filter((name) => name !== "config"))("in %s", async (name) => {
    const opened = await openWithData(name);
    const { page } = opened;
    expect(await tooSmall(page)).toEqual([]);
    if (!GROWS.includes(name)) {
      await page.setViewportSize(minSize(name as WindowName));
      await page.waitForTimeout(200);
      expect(await tooSmall(page)).toEqual([]);
    }
    if (name === "pits") {
      for (const tab of ["Undercut", "Strategy"]) {
        await page.getByRole("button", { name: tab }).click();
        expect(await tooSmall(page)).toEqual([]);
        await page.setViewportSize({ width: 760, height: 500 });
        await page.waitForTimeout(200);
        expect(await tooSmall(page)).toEqual([]);
      }
    }
    await check(opened);
  });
});

describe("with Reduce motion on", () => {
  /** What moves by itself. The ring of "What I missed" may: it fills in steps, and its end closes the line. */
  const moving = (page: Page) =>
    page.evaluate(() =>
      document
        .getAnimations()
        .filter((a) => !(a.effect as KeyframeEffect).getTiming().easing?.startsWith("steps") && !getComputedStyle((a.effect as KeyframeEffect).target!).animationTimingFunction.startsWith("steps"))
        .map((a) => (a as CSSAnimation).animationName ?? a.constructor.name),
    );

  it.concurrent.each(Object.keys(SCREENS))("nothing moves in %s", async (name) => {
    const opened = await openWithData(name);
    const { page } = opened;
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.waitForTimeout(100);
    expect(await moving(page)).toEqual([]);
    const slides = await page.evaluate(() => [...document.querySelectorAll("*")].filter((e) => parseFloat(getComputedStyle(e).transitionDuration) > 0).length);
    expect(slides).toBe(0);
    await check(opened);
  });

  it.concurrent("the crash alert is as red as when it flashes, all the time", async () => {
    const opened = await openWithData("crash");
    const { page } = opened;
    const alert = page.locator(".flash");
    expect(await alert.evaluate((e) => getComputedStyle(e).animationName)).not.toBe("none");
    await page.emulateMedia({ reducedMotion: "reduce" });
    for (const wait of [0, 300, 300]) {
      await page.waitForTimeout(wait);
      expect(await alert.evaluate((e) => getComputedStyle(e).backgroundColor)).toBe("rgb(229, 9, 10)");
    }
    await check(opened);
  });
});

it("flashes at most three times a second, also without Reduce motion", async () => {
  const opened = await openWithData("crash");
  const timing = await opened.page.locator(".flash").evaluate((e) => {
    const { duration, iterations } = (e.getAnimations()[0].effect as KeyframeEffect).getTiming();
    return { perSecond: 1000 / Number(duration), seconds: (Number(duration) * iterations!) / 1000 };
  });
  expect(timing.perSecond).toBeLessThanOrEqual(3);
  expect(timing.seconds).toBeLessThanOrEqual(5);
  await check(opened);
});

describe("the settings window with the keyboard", () => {
  const focused = (page: Page) => page.evaluate(() => document.activeElement?.id || document.activeElement?.className || "");

  it.concurrent("goes on where you were after another view", async ({ expect }) => {
    const opened = await open("config", "en", race);
    const { page } = opened;
    for (const id of ["open-about", "open-shortcuts"]) {
      await page.locator(`#${id}`).focus();
      await page.keyboard.press("Enter");
      await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute("role"))).toBe("group");
      await page.locator(".back").press("Enter");
      await expect.poll(() => focused(page)).toBe(id);
    }
    await check(opened);
  });

  it.concurrent("goes along to the page and back in a narrow window", async ({ expect }) => {
    const opened = await open("config", "en", race);
    const { page } = opened;
    await page.setViewportSize({ width: 420, height: 800 });
    await page.locator("#page-text").press("Enter");
    await expect.poll(() => focused(page)).toContain("to-list");
    await page.keyboard.press("Enter");
    await expect.poll(() => focused(page)).toBe("page-text");
    await check(opened);
  });

  it.concurrent("shows where you are on every stop, and every control has a name", async () => {
    const opened = await open("config", "en", race);
    const { page } = opened;
    await page.locator("#tile-racecontrol").waitFor();
    const stops: { name: string; ring: boolean }[] = [];
    for (let i = 0; i < 60; i++) {
      await page.keyboard.press("Tab");
      const stop = await page.evaluate(() => {
        const e = document.activeElement as HTMLElement;
        if (e === document.body) return null;
        const label = e.getAttribute("aria-labelledby")?.split(" ").map((id) => document.getElementById(id)?.textContent ?? "").join(" ");
        // The language list lies invisibly over the flag; the box around it has the ring.
        const ring = [e, e.closest(".language")].some((x) => x && getComputedStyle(x).outlineStyle !== "none");
        return { name: (label || e.getAttribute("aria-label") || e.textContent || "").trim(), ring };
      });
      if (!stop) break;
      stops.push(stop);
    }
    expect(stops.length).toBeGreaterThan(30);
    expect(stops.filter((s) => !s.name || !s.ring)).toEqual([]);
    await check(opened);
  });
});
