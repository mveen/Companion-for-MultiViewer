// The page on the phone, in a real browser at the size of a phone, with a small server
// in place of Companion (the real one is tested in src-tauri/tests/phone.rs).
// Run with `npm run build && npm run test:screens`.
// @ts-expect-error type error without @types/node package
import { existsSync, readFileSync } from "node:fs";
// @ts-expect-error type error without @types/node package
import { createServer } from "node:http";
// @ts-expect-error type error without @types/node package
import process from "node:process";
import { chromium, type Browser, type Page } from "playwright-core";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { race, safetyCar, sync, waiting } from "./data";
import { SUPPORTED_LOCALES } from "../lib/i18n/core";

const build = new URL("../../build/", import.meta.url);
const KEY = "0123456789abcdef".repeat(4);
const PORTRAIT = { width: 360, height: 740 };
const LANDSCAPE = { width: 740, height: 360 };
const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Mobile/15E148 Safari/604.1";
const TYPES: Record<string, string> = { js: "text/javascript", css: "text/css", png: "image/png", woff2: "font/woff2" };

type Asked = { do: string; [key: string]: unknown };
type Mac = { origin: string; acts: Asked[]; send: (event: string, payload: unknown) => void; answer: object; key: string; close: () => void };

/** Companion on the Mac, as far as the phone can see. */
async function mac(events: Record<string, unknown>): Promise<Mac> {
  const open = new Set<{ write: (text: string) => void; end: () => void }>();
  const line = (event: string, payload: unknown) => `${JSON.stringify({ event, payload })}\n`;
  const server = createServer((request: any, response: any) => {
    const path = new URL(request.url, "http://x").pathname;
    if (path.startsWith("/api/")) {
      if (request.headers.authorization !== `Bearer ${state.key}`) return response.writeHead(401).end();
      if (path === "/api/events") {
        response.writeHead(200, { "Content-Type": "application/x-ndjson" });
        response.write(Object.entries(events).map(([e, p]) => line(e, p)).join(""));
        open.add(response);
        return;
      }
      let body = "";
      request.on("data", (part: unknown) => (body += String(part)));
      request.on("end", () => {
        state.acts.push(JSON.parse(body));
        response.writeHead(200, { "Content-Type": "application/json" }).end(JSON.stringify(state.answer));
      });
      return;
    }
    const file = new URL(path === "/phone" ? "index.html" : path.slice(1), build);
    if (!existsSync(file)) return response.writeHead(404).end();
    response.writeHead(200, { "Content-Type": path === "/phone" ? "text/html" : (TYPES[path.split(".").pop()!] ?? "text/plain") });
    response.end(readFileSync(file));
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  const state: Mac = {
    origin: `http://127.0.0.1:${server.address().port}`,
    acts: [],
    answer: { ok: true, detail: null },
    key: KEY,
    send: (event, payload) => open.forEach((r) => r.write(line(event, payload))),
    close: () => {
      open.forEach((r) => r.end());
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
  browser = await chromium.launch(executablePath ? { executablePath } : { channel: "chrome" });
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

  it("comes back by itself when the connection drops, and forgets a key that no longer works", async () => {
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
      mac.key = "a".repeat(64);
      await page.reload();
      await text(page, "Pair this phone");
    });
  });

  it("keeps the key in the address on an iPhone only, for the icon on the home screen", async () => {
    const hash = (page: Page) => page.evaluate(() => location.hash);
    await withPhone(replay(race.shared), PORTRAIT, async (page) => {
      await text(page, "Hamilton");
      expect(await hash(page)).toBe("");
      expect(await page.locator('link[rel="apple-touch-icon"]').count()).toBe(0);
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
      // Unpaired: the old key goes away everywhere.
      mac.key = "a".repeat(64);
      await page.reload();
      await text(page, "Pair this phone");
      expect(await hash(page)).toBe("");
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
        // Only here, on 127.0.0.1, does the browser offer a real wake lock.
        delete (Navigator.prototype as any).wakeLock;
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

  it("does not move with Reduce motion on, and has no text under 11 px", async () => {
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
    });
  });
});
