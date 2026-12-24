// @ts-nocheck: a plain JavaScript build tool, run by Node; Node type definitions are not installed.
// Draws docs/images/palette.svg, the colours in docs/design-system.md, from the real
// colours in theme.css and config.css. Run `npm run palette` after changing a colour;
// src/lib/docs.test.ts fails when the picture is out of date.
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = new URL("../", import.meta.url);
export const PICTURE = "docs/images/palette.svg";

/** The named colours in one block of CSS: [["panel", "#1b1c27"], …]. */
export function colours(css, prefix = "") {
  return [...css.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6})\s*;/gi)].filter(([, name]) => name.startsWith(prefix)).map(([, name, hex]) => [name, hex]);
}

const WIDTH = 960;
const COLUMNS = 5;
const CELL = { width: WIDTH / COLUMNS, height: 92 };

/** A heading with a grid of swatches under it. */
function block(title, list, top) {
  const cells = list.map(([name, hex], i) => {
    const x = 16 + (i % COLUMNS) * CELL.width;
    const y = top + 40 + Math.floor(i / COLUMNS) * CELL.height;
    return `<rect x="${x}" y="${y}" width="${CELL.width - 24}" height="40" rx="2" fill="${hex}" stroke="#808080" stroke-opacity=".5"/>
<text x="${x}" y="${y + 56}" class="n">--${name}</text><text x="${x}" y="${y + 71}" class="h">${hex}</text>`;
  });
  return { svg: `<text x="16" y="${top + 26}" class="t">${title}</text>\n${cells.join("\n")}`, height: 48 + Math.ceil(list.length / COLUMNS) * CELL.height };
}

export function picture(theme, config) {
  const [dark, light] = config.split(':root[data-theme="light"]');
  const parts = [
    ["Overlay windows (theme.css)", colours(theme)],
    ["Settings window, dark (config.css)", colours(dark, "c-")],
    ["Settings window, light (config.css)", colours(light, "c-")],
  ];
  let top = 0;
  const svg = parts.map(([title, list]) => {
    const { svg: text, height } = block(title, list, top);
    top += height;
    return text;
  });
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${WIDTH} ${top}" width="${WIDTH}" height="${top}" role="img" aria-label="The named colours of Companion">
<style>text{font-family:-apple-system,"Segoe UI",sans-serif;fill:#151722}.t{font-size:16px;font-weight:700}.n{font-size:12px}.h{font-size:11px;fill:#555b6c}</style>
<rect width="100%" height="100%" fill="#ffffff"/>
${svg.join("\n")}
</svg>
`;
}

export function current() {
  const read = (path) => readFileSync(new URL(path, root), "utf8");
  return picture(read("src/lib/theme.css"), read("src/lib/config/config.css"));
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  writeFileSync(new URL(PICTURE, root), current());
  console.log(`Wrote ${PICTURE}`);
}
