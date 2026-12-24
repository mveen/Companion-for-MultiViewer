// The app has one logo. Old ones came back twice, so this compares every logo file with
// src-tauri/icons/icon.png, in a real browser: it can read all their formats.
import { readdirSync, readFileSync } from "node:fs";
import process from "node:process";
import { chromium, type Browser } from "playwright-core";
import { afterAll, beforeAll, expect, it } from "vitest";

const root = new URL("../../", import.meta.url);
const LOGO = "src-tauri/icons/icon.png";
/** Folders that hold no other pictures than the logo. */
const FOLDERS = ["static/", "src-tauri/icons/", "website/"];
const TYPES: Record<string, string> = { png: "image/png", ico: "image/x-icon", svg: "image/svg+xml", webp: "image/webp", jpg: "image/jpeg" };
/** The average difference per colour, from 0 to 255. The same logo in another size stays below 8, the old one was at 36. */
const SAME = 15;

const extension = (file: string) => file.split(".").pop()!.toLowerCase();
const files = FOLDERS.flatMap((folder) => readdirSync(new URL(folder, root)).map((name: string) => folder + name)).filter((f) => extension(f) in TYPES || extension(f) === "icns");

/** The PNG pictures inside an icon for macOS; its smallest two sizes have an older format. */
function insideIcns(bytes: Buffer): Buffer[] {
  const found: Buffer[] = [];
  for (let at = 8; at < bytes.length; at += bytes.readUInt32BE(at + 4)) {
    const picture = bytes.subarray(at + 8, at + bytes.readUInt32BE(at + 4));
    if (picture.subarray(1, 4).toString("latin1") === "PNG") found.push(picture);
  }
  return found;
}

function pictures(file: string): string[] {
  const bytes = readFileSync(new URL(file, root));
  const icns = extension(file) === "icns";
  return (icns ? insideIcns(bytes) : [bytes]).map((b) => `data:${icns ? "image/png" : TYPES[extension(file)]};base64,${b.toString("base64")}`);
}

let browser: Browser;
beforeAll(async () => {
  const executablePath: string | undefined = process.env.CHROME_PATH;
  browser = await chromium.launch(executablePath ? { executablePath } : { channel: "chrome" });
});
afterAll(() => browser?.close());

/** How much a picture differs from the logo. On the website it fills the whole picture, in the app it has a border. */
async function difference(picture: string): Promise<number> {
  const page = await browser.newPage();
  try {
    return await page.evaluate(
      async ([logo, other]) => {
        const SIZE = 64;
        const BORDER = 48 / 512;
        const look = async (source: string, border: number) => {
          const image = new Image();
          image.src = source;
          await image.decode();
          const canvas = document.createElement("canvas");
          canvas.width = canvas.height = SIZE;
          const context = canvas.getContext("2d")!;
          const full = SIZE / (1 - 2 * border);
          context.drawImage(image, -border * full, -border * full, full, full);
          // Without the edge: the corners are not round everywhere.
          return context.getImageData(8, 8, SIZE - 16, SIZE - 16).data;
        };
        const right = await look(logo, BORDER);
        const differs = (data: Uint8ClampedArray) => data.reduce((sum, value, i) => sum + Math.abs(value - right[i]), 0) / data.length;
        return Math.min(differs(await look(other, BORDER)), differs(await look(other, 0)));
      },
      [pictures(LOGO)[0], picture],
    );
  } finally {
    await page.close();
  }
}

it("finds the logo files", () => {
  expect(files).toEqual(expect.arrayContaining([LOGO, "static/app-icon.png", "src-tauri/icons/icon.icns", "website/favicon.ico"]));
  expect(pictures("src-tauri/icons/icon.icns").length).toBeGreaterThan(4);
});

it.each(files)("%s is the logo of the app", async (file) => {
  for (const picture of pictures(file)) expect(await difference(picture)).toBeLessThan(SAME);
});
