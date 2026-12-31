// The documentation is checked against the code, so it cannot quietly fall behind:
// links between files, the privacy page, the picture of the colours and the core's files.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { CONNECTIONS, STORED, type ConnectionKey } from "./about";
import { current, PICTURE } from "../../tools/palette.mjs";

const root = new URL("../../", import.meta.url);
const read = (path: string): string => readFileSync(new URL(path, root), "utf8");
const inFolder = (dir: string) => (readdirSync(new URL(dir, root)) as string[]).filter((f) => f.endsWith(".md")).map((f) => dir + f);
const DOCS = [...inFolder("./"), ...inFolder("docs/"), ...inFolder("tools/")];

/** The anchor GitHub gives a heading. */
const anchor = (heading: string) =>
  heading
    .toLowerCase()
    .replace(/`|\[|\]\([^)]*\)/g, "")
    .replace(/[^\p{L}\p{N}\s_-]/gu, "")
    .trim()
    .replace(/\s/g, "-");

const withoutCode = (text: string) => text.replace(/```[\s\S]*?```/g, "");

function anchors(path: string): string[] {
  return [...withoutCode(read(path)).matchAll(/^#{1,6} (.+)$/gm)].map((m) => anchor(m[1]));
}

describe("links in the documentation", () => {
  it.each(DOCS)("%s points at files and headings that exist", (path) => {
    const text = withoutCode(read(path));
    const links = [...text.matchAll(/\]\(([^)\s]+)\)/g), ...text.matchAll(/(?:src|href)="([^"]+)"/g)].map((m) => m[1]);
    for (const link of links.filter((l) => !/^https?:/.test(l))) {
      const [file, heading] = link.split("#");
      const target = file ? new URL(file, new URL(path, root)) : new URL(path, root);
      expect(existsSync(target), `${path}: ${link}`).toBe(true);
      if (heading) expect(anchors(target.pathname.slice(root.pathname.length)), `${path}: ${link}`).toContain(heading);
    }
  });
});

describe("the documentation matches the code", () => {
  it("PRIVACY.md names every connection and everything that is stored", () => {
    const text = read("PRIVACY.md");
    for (const host of CONNECTIONS.flatMap((c) => c.hosts)) expect(text).toContain(`\`${host}\``);
    for (const { name } of STORED) expect(text).toContain(`\`${name}\``);
  });

  it("the feature page names every connection", () => {
    // What the row of each connection is called on the page.
    const names: Record<ConnectionKey, string> = {
      multiviewer: "MultiViewer, on your Mac",
      circuits: "MultiViewer’s public API",
      openf1: "OpenF1",
      f1tv: "F1 TV",
      updates: "GitHub",
      librewxr: "LibreWXR",
      openmeteo: "Open-Meteo",
      openfreemap: "OpenFreeMap",
      rainviewer: "RainViewer",
      hue: "Philips Hue Bridge",
      phone: "Your phone",
    };
    const rows = [...read("website/index.html").matchAll(/<th scope="row">([^<]+)<\/th>/g)].map((m) => m[1]);
    expect(rows.sort()).toEqual(CONNECTIONS.map((c) => names[c.key]).sort());
  });

  it("the picture of the colours is up to date (npm run palette)", () => {
    expect(read(PICTURE)).toBe(current());
  });

  it("coding-standards.md says of every document when to look at it", () => {
    const list = read("docs/coding-standards.md").split("\n## Documentation\n")[1];
    for (const path of DOCS) expect(list, path).toContain(`| [${path.split("/").pop()}](`);
  });

  it("architecture.md places every file of the core", () => {
    const text = read("docs/architecture.md");
    const files = (readdirSync(new URL("src-tauri/src/", root)) as string[]).map((f) => f.replace(".rs", ""));
    for (const file of files) expect(text).toContain(`\`${file}\``);
  });
});
