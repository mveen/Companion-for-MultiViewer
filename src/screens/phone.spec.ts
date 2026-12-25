// The page on the phone, in a real browser at the size of a phone, with a small server
// in place of Companion (the real one is tested in src-tauri/tests/phone.rs).
// Run with `npm run build && npm run test:screens`.
import { existsSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import process from "node:process";
import { chromium, type Browser, type Page } from "playwright-core";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { race, safetyCar, sync, waiting } from "./data";
import { digitWidths } from "./digits";
import { SUPPORTED_LOCALES } from "../lib/i18n/core";
import { hello, seal, sessionKeys, unseal, type Use } from "../lib/phone/seal";

const build = new URL("../../build/", import.meta.url);
const KEY = "0123456789abcdef".repeat(4);
const PORTRAIT = { width: 360, height: 740 };
const LANDSCAPE = { width: 740, height: 360 };
const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Mobile/15E148 Safari/604.1";
/** A name that is not this computer: over http the browser then offers no encryption, as on a real phone. */
const HOST = "mac.test";
const TYPES: Record<string, string> = { js: "text/javascript", css: "text/css", png: "image/png", woff2: "font/woff2" };

type Asked = { do: string; [key: string]: unknown };
type Mac = { origin: string; acts: Asked[]; send: (event: string, payload: unknown) => void; answer: object; key: string; close: () => void; lock: () => void };
type Line = { keys: Record<Use, Uint8Array>; number: number; write: (bytes: Uint8Array) => void; end: () => void };

/** Companion on the Mac, as far as the phone can see. */
async function mac(events: Record<string, unknown>): Promise<Mac> {
  const lines = new Set<Line>();
  const known = new Map<string, Record<Use, Uint8Array>>();
  const hex = (bytes: Uint8Array) => [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
  const news = (line: Line, list: object[]) => {
    const sealed = seal(line.keys.events, line.number++, JSON.stringify({ clock: 0, news: list }));
    const length = new Uint8Array(4);
    new DataView(length.buffer).setUint32(0, sealed.length);
    line.write(length);
    line.write(sealed);
  };
  const api = (path: string, body: Uint8Array, response: any) => {
    if (path === "/api/hello") {
      const phone = body.slice(0, 32);
      if (hex(hello(state.key, phone)) !== hex(body)) return response.writeHead(401).end();
      const ours = crypto.getRandomValues(new Uint8Array(32));
      known.set(hex(ours), sessionKeys(state.key, phone, ours));
      return response.writeHead(200).end(ours);
    }
    const keys = known.get(hex(body.slice(0, 32)));
    if (!keys) return response.writeHead(403).end();
    response.writeHead(200);
    if (path === "/api/events") {
      unseal(keys.open, 0, body.slice(32));
      const line: Line = { keys, number: 0, write: (bytes) => response.write(bytes), end: () => response.end() };
      lines.add(line);
      return news(line, Object.entries(events).map(([event, payload]) => ({ event, payload })));
    }
    const number = body[39];
    state.acts.push((JSON.parse(unseal(keys.act, number, body.slice(40))) as { act: Asked }).act);
    response.end(seal(keys.answer, number, JSON.stringify(state.answer)));
  };
  const server = createServer((request: any, response: any) => {
    const path = new URL(request.url, "http://x").pathname;
    if (path.startsWith("/api/")) {
      const parts: Uint8Array[] = [];
      request.on("data", (part: Uint8Array) => parts.push(part));
      request.on("end", () => api(path, new Uint8Array(parts.flatMap((part) => [...part])), response));
      return;
    }
    const file = new URL(path === "/phone" ? "index.html" : path.slice(1), build);
    if (!existsSync(file)) return response.writeHead(404).end();
    response.writeHead(200, { "Content-Type": path === "/phone" ? "text/html" : (TYPES[path.split(".").pop()!] ?? "text/plain") });
    response.end(readFileSync(file));
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  const state: Mac = {
    origin: `http://${HOST}:${(server.address() as AddressInfo).port}`,
    acts: [],
    answer: { ok: true, detail: null },
    key: KEY,
    send: (event, payload) => lines.forEach((line) => news(line, [{ event, payload }])),
    lock: () => {
      state.key = "a".repeat(64);
      lines.forEach((line) => line.end());
      lines.clear();
    },
    close: () => {
      lines.forEach((line) => line.end());
      server.closeAllConnections();
      server.close();
    },
  };
  return state;
}

const settings = { drivers: ["44", "", "", ""] };
const replay = (shared: Record<string, unknown>, more: object = {}) => ({
  ...shared,
  sync,
  away: null,
  "settings-changed": settings,
  "locale-changed": "en",
  directorOpen: false,
  ...more,
});

let browser: Browser;
beforeAll(async () => {
  if (!existsSync(new URL("index.html", build))) throw new Error("Run `npm run build` first.");
  const executablePath: string | undefined = process.env.CHROME_PATH;
  browser = await chromium.launch({ ...(executablePath ? { executablePath } : { channel: "chrome" }), args: [`--host-resolver-rules=MAP ${HOST} 127.0.0.1`] });
});
afterAll(() => browser?.close());

async function withPhone(events: Record<string, unknown>, viewport: { width: number; height: number }, look: (page: Page, mac: Mac) => Promise<void>, hash = `#${KEY}`, userAgent?: string) {
  const server = await mac(events);
  const context = await browser.newContext({ viewport, hasTouch: true, isMobile: true, userAgent });
  context.setDefaultTimeout(8000);
  const page = await context.newPage();
  const problems: string[] = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => {
    if (m.type() === "error" && !m.text().startsWith("Failed to load resource")) problems.push(m.text());
  });
  try {
    await page.goto(`${server.origin}/phone${hash}`);
    await look(page, server);
    expect(await page.locator("body").innerText()).not.toMatch(/undefined|NaN|\[object Object\]/);
    expect(problems).toEqual([]);
  } finally {
    await context.close();
    server.close();
  }
}

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const text = (page: Page, value: string) => page.getByText(value, { exact: false }).filter({ visible: true }).first().waitFor();

/** Nothing sticks out sideways, and every button is large enough for a thumb. */
async function fits(page: Page) {
  const wrong = await page.evaluate(() => {
    const out: string[] = [];
    if (document.documentElement.scrollWidth > innerWidth) out.push("page too wide");
    for (const s of document.querySelectorAll("section, .rest, .more, .centre")) if (s.scrollWidth > s.clientWidth + 1) out.push(`${s.className || s.tagName}: ${s.scrollWidth} > ${s.clientWidth}`);
    for (const b of document.querySelectorAll("button:not(nav button):not(.shade)")) {
      const { width, height } = b.getBoundingClientRect();
      if (width > 0 && (width < 47.5 || height < 47.5)) out.push(`small button ${b.textContent || b.getAttribute("aria-label")}: ${width}×${height}`);
    }
    return out;
  });
  expect(wrong).toEqual([]);
}

describe("the page on the phone", () => {
  it.concurrent.each(SUPPORTED_LOCALES)("fits upright and on its side, with every panel (%s)", async (locale) => {
    for (const viewport of [PORTRAIT, LANDSCAPE]) {
      const director = { tla: "LEC", colour: "#e8002d", reason: { key: "director.why.battle", params: { position: 3, gap: "0.4", tla: "NOR" } }, held: false, canNext: true };
      await withPhone(replay(race.shared, { "locale-changed": locale, directorOpen: true, "director-state": director }), viewport, async (page) => {
        await text(page, "Hamilton");
        await page.waitForFunction((l) => document.documentElement.lang.startsWith(l), locale);
        await fits(page);
        await page.locator(".buttons button").last().click();
        await page.locator(".more .now", { hasText: "LEC" }).waitFor();
        await fits(page);
      });
      const away = { state: "away", since: 1, sinceLap: 3, before: [{ number: "44", tla: "HAM", colour: "#e8002d", position: 9, out: false }] };
      await withPhone(replay(safetyCar.shared, { "locale-changed": locale, away }), viewport, async (page) => {
        await page.locator(".band").waitFor();
        await fits(page);
      });
    }
  });

  it("pairs once, hides the key, and stays paired", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page) => {
      await text(page, "Hamilton");
      expect(new URL(page.url()).hash).toBe("");
      await page.reload();
      await text(page, "Hamilton");
    });
  });

  it("without the code it only says how to pair", async () => {
    for (const hash of ["", `#${"f".repeat(64)}`]) {
      await withPhone(replay(race.shared), PORTRAIT, async (page, mac) => {
        await text(page, "Pair this phone");
        expect(await page.locator("body").innerText()).not.toContain("Hamilton");
        expect(mac.acts).toEqual([]);
      }, hash);
    }
  });

  it("the buttons do what they say", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page, mac) => {
      await text(page, "Hamilton");
      await button(page, "Pause all screens").click();
      await expect.poll(() => mac.acts).toEqual([{ do: "pauseAll" }]);
      mac.send("sync", { ...sync, state: "paused" });
      await button(page, "Play all screens").waitFor();
      await button(page, "Back 10 seconds").click();
      await button(page, "Forward 10 seconds").click();
      await expect.poll(() => mac.acts.map((a) => a.do)).toEqual(["pauseAll", "back", "forward"]);
      // No red flag now, and no jump to come back from.
      await button(page, "More buttons").click();
      expect(await button(page, "Skip red flag").isDisabled()).toBe(true);
      expect(await button(page, "Back to where I was").isDisabled()).toBe(true);
      // The Director window is closed.
      expect(await page.getByText("Hold").count()).toBe(0);
    });
  });

  it("tells why a button did not work", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page, mac) => {
      await text(page, "Hamilton");
      mac.answer = { ok: false, error: "noPlayers" };
      await button(page, "Back 10 seconds").click();
      await text(page, "no MultiViewer screen");
    });
  });

  it("live, you cannot rewind or jump", async () => {
    await withPhone(replay(race.shared, { sync: { ...sync, live: true } }), PORTRAIT, async (page) => {
      await button(page, "Pause all screens").waitFor();
      await text(page, "Live");
      expect(await button(page, "Back 10 seconds").isDisabled()).toBe(true);
      expect(await page.locator("section li button").first().isDisabled()).toBe(true);
    });
  });

  it("a tap on a moment jumps to it", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page, mac) => {
      await page.locator("section li button").first().click();
      await expect.poll(() => mac.acts[0]).toMatchObject({ do: "jump", before: 15 });
      const moments = race.shared.moments as { at: number }[];
      expect(moments.map((m) => m.at)).toContain(mac.acts[0].at);
    });
  });

  it("a tap on a name lights him up", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page, mac) => {
      await page.getByRole("navigation").getByRole("button").nth(2).click();
      const name = page.locator("li [data-driver='16']").last();
      await name.tap();
      await expect.poll(() => mac.acts).toEqual([{ do: "click", number: "16" }]);
      mac.send("clicked", "16");
      await expect.poll(() => page.locator("li[data-clicked-row] [data-clicked]").count()).toBe(1);
    });
  });

  it("steps away and comes back to what you missed", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page, mac) => {
      await text(page, "Hamilton");
      await button(page, "More buttons").click();
      await page.getByRole("button", { name: "Step away" }).click();
      await expect.poll(() => mac.acts).toEqual([{ do: "away" }]);
      const since = (race.shared.moments as { at: number }[])[0].at;
      const place = { number: "44", tla: "HAM", colour: "#e8002d", position: 9, out: false };
      mac.send("away", { state: "away", since, sinceLap: 3, before: [place] });
      await text(page, "Away since lap 3");
      await page.getByRole("button", { name: "I'm back" }).click();
      await expect.poll(() => mac.acts.length).toBe(2);
      mac.send("away", { state: "back", since, sinceLap: 3, until: since + 600_000, untilLap: 9, before: [place], after: [], moments: race.shared.moments, stops: [] });
      await text(page, "Away 10 min");
      await expect.poll(() => page.locator("nav button").last().getAttribute("aria-current")).toBe("page");
    });
  });

  it("holds the Director's shot while its window is open", async () => {
    const director = { tla: "LEC", colour: "", reason: null, held: false, canNext: false };
    await withPhone(replay(race.shared, { directorOpen: true, "director-state": director }), PORTRAIT, async (page, mac) => {
      await text(page, "Hamilton");
      await button(page, "More buttons").click();
      await button(page, "Hold").click();
      await expect.poll(() => mac.acts).toEqual([{ do: "directorHold", on: true }]);
      expect(await button(page, "Next").isDisabled()).toBe(true);
    });
  });

  it("needs no encryption of the browser, which a page over http does not get", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page, mac) => {
      await text(page, "Hamilton");
      expect(await page.evaluate(() => [isSecureContext, typeof crypto.subtle])).toEqual([false, "undefined"]);
      expect(new URL(mac.origin).hostname).toBe(HOST);
    });
  });

  it("never sends the key", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page) => {
      const sent: string[] = [];
      page.on("request", (r) => sent.push(r.url(), JSON.stringify(r.headers()), r.postDataBuffer()?.toString("hex") ?? "", r.postData() ?? ""));
      await page.reload();
      await text(page, "Hamilton");
      await button(page, "Pause all screens").click();
      await expect.poll(() => sent.some((s) => s.endsWith("/api/do"))).toBe(true);
      expect(sent.filter((s) => s.includes(KEY) || s.includes("pauseAll"))).toEqual([]);
    }, undefined, IPHONE);
  });

  it("sends a button pressed while the connection comes back, and quick ones in order", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page, mac) => {
      await text(page, "Hamilton");
      const { key } = mac;
      mac.lock();
      mac.key = key;
      await text(page, "Connecting");
      await page.evaluate(() => {
        const [back, , forward] = document.querySelectorAll<HTMLButtonElement>(".buttons button");
        for (const b of [back, back, forward, back]) b.click();
      });
      await expect.poll(() => mac.acts.map((a) => a.do), { timeout: 6000 }).toEqual(["back", "back", "forward", "back"]);
    });
  });

  it("comes back by itself when the connection drops, and says so when its key no longer works", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page, mac) => {
      await text(page, "Hamilton");
      mac.key = "a".repeat(64);
      mac.close();
      await text(page, "Connecting");
      // The last data stays on screen.
      await text(page, "Hamilton");
    });
    await withPhone(replay(race.shared), PORTRAIT, async (page, mac) => {
      await text(page, "Hamilton");
      const { key } = mac;
      mac.lock();
      await text(page, "Pair this phone");
      // Anyone on the network can give that answer, so the phone keeps its key and tries again later.
      mac.key = key;
      await page.reload();
      await text(page, "Hamilton");
      // Scanning the new code works in the open page as well.
      mac.lock();
      await text(page, "Pair this phone");
      await page.evaluate((k) => (location.hash = k), mac.key);
      await text(page, "Hamilton");
    });
  });

  it("keeps the key in the address on an iPhone only, for the icon on the home screen", async () => {
    const hash = (page: Page) => page.evaluate(() => location.hash);
    await withPhone(replay(race.shared), PORTRAIT, async (page) => {
      await text(page, "Hamilton");
      expect(await hash(page)).toBe("");
      expect(await page.locator('link[rel="apple-touch-icon"]').count()).toBe(0);
      // The browser on Android takes this one for the home screen.
      expect(await page.locator('link[rel="icon"]').getAttribute("href")).toMatch(/\/app-icon\.png$/);
    });
    await withPhone(replay(race.shared), PORTRAIT, async (page, mac) => {
      await text(page, "Hamilton");
      expect(await hash(page)).toBe(`#${KEY}`);
      expect(await page.locator('link[rel="apple-touch-icon"]').count()).toBe(1);
      // The icon starts with nothing but that address.
      await page.evaluate(() => localStorage.clear());
      await page.reload();
      await text(page, "Hamilton");
      // Opened without the key, as from a bookmark: it comes back in the address.
      await page.goto("about:blank");
      await page.goto(`${mac.origin}/phone`);
      await text(page, "Hamilton");
      expect(await hash(page)).toBe(`#${KEY}`);
      // Unpaired: with the new code the new key takes the place of the old one.
      mac.key = "a".repeat(64);
      await page.reload();
      await text(page, "Pair this phone");
      await page.goto("about:blank");
      await page.goto(`${mac.origin}/phone#${mac.key}`);
      await text(page, "Hamilton");
      expect(await hash(page)).toBe(`#${mac.key}`);
    }, undefined, IPHONE);
  });

  it.concurrent.each(SUPPORTED_LOCALES)("explains the home screen where there is no full screen (%s)", async (locale) => {
    await withPhone(replay(race.shared, { "locale-changed": locale }), PORTRAIT, async (page) => {
      await page.addInitScript(() => Object.defineProperty(document, "fullscreenEnabled", { get: () => false }));
      await page.reload();
      await text(page, "Hamilton");
      await page.locator(".buttons button").last().click();
      await page.locator(".more > p.muted").last().waitFor();
      expect(await page.locator(".more .two").last().locator("button").count()).toBe(1);
      await fits(page);
    }, undefined, IPHONE);
  });

  it("starts the film that keeps the screen on again when it stops", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page) => {
      // The film is not part of the page: catch it when it starts.
      await page.addInitScript(() => {
        const play = HTMLMediaElement.prototype.play;
        HTMLMediaElement.prototype.play = function () {
          (window as any).film = this;
          return play.call(this);
        };
      });
      await page.reload();
      await text(page, "Hamilton");
      const playing = () => page.evaluate(() => !!(window as any).film && !(window as any).film.paused);
      expect(await playing()).toBe(false);
      await page.locator("header").click();
      await expect.poll(playing).toBe(true);
      await page.evaluate(() => (window as any).film.pause());
      expect(await playing()).toBe(false);
      await expect.poll(playing, { timeout: 4000 }).toBe(true);
      // Switched off it stays off.
      await button(page, "More buttons").click();
      await page.getByRole("switch", { name: "Screen stays on" }).click();
      await page.waitForTimeout(900);
      expect(await playing()).toBe(false);
    });
  });

  it("waits for a session", async () => {
    await withPhone(replay(waiting.shared, { sync: { ...sync, state: "noPlayers" } }), PORTRAIT, async (page) => {
      await text(page, "No session");
      await text(page, "No video open");
      expect(await button(page, "Pause all screens").isDisabled()).toBe(true);
      await fits(page);
    });
  });

  it("does not move with Reduce motion on, has no text under 11 px and digits of equal width", async () => {
    await withPhone(replay(race.shared), PORTRAIT, async (page) => {
      await page.emulateMedia({ reducedMotion: "reduce" });
      await text(page, "Hamilton");
      await page.locator("nav button").last().click();
      // At once, instead of sliding past the pages in between.
      expect(await page.locator(".pager").evaluate((e) => Math.round((e.scrollLeft / e.scrollWidth) * 4))).toBe(3);
      await button(page, "More buttons").click();
      await page.locator(".more").waitFor();
      expect(await page.evaluate(() => document.getAnimations().length)).toBe(0);
      const small = await page.evaluate(() =>
        [...document.querySelectorAll("main *")].filter((e) => [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim()) && parseFloat(getComputedStyle(e).fontSize) < 11).map((e) => e.textContent),
      );
      expect(small).toEqual([]);
      expect(await page.evaluate(digitWidths)).toEqual([1, 1, 1, 1]);
    });
  });
});
