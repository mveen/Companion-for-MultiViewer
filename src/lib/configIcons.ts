// Icons of the tiles in the configuration window. They come straight from two
// open-source icon sets, so the About view lists them with their licences:
// Tabler Icons (MIT, https://tabler.io/icons) and Lucide (ISC, https://lucide.dev).
import type { WindowName } from "./windows";
import racecontrol from "@tabler/icons/outline/message-2-exclamation.svg?raw";
import sectors from "@tabler/icons/outline/progress-alert.svg?raw";
import crash from "@tabler/icons/outline/alert-triangle.svg?raw";
import radar from "@tabler/icons/outline/cloud-rain.svg?raw";
import moments from "@tabler/icons/outline/history.svg?raw";
import missed from "@tabler/icons/outline/door-exit.svg?raw";
import battles from "@tabler/icons/outline/vs.svg?raw";
import quali from "@tabler/icons/outline/user-minus.svg?raw";
import potential from "@tabler/icons/outline/gauge.svg?raw";
import crossover from "@tabler/icons/outline/droplet-half-2.svg?raw";
import driver from "@tabler/icons/outline/helmet.svg?raw";
import pits from "lucide-static/icons/timer-reset.svg?raw";
import tyres from "@tabler/icons/outline/wheel.svg?raw";
import longruns from "@tabler/icons/outline/chart-line.svg?raw";
import director from "@tabler/icons/outline/camera-rotate.svg?raw";
import bulb from "@tabler/icons/outline/bulb.svg?raw";
import setup from "@tabler/icons/outline/layout-dashboard.svg?raw";
import sync from "@tabler/icons/outline/refresh.svg?raw";
import text from "@tabler/icons/outline/text-size.svg?raw";
import info from "@tabler/icons/outline/info-circle.svg?raw";
import check from "@tabler/icons/outline/circle-check.svg?raw";
import move from "@tabler/icons/outline/arrows-move.svg?raw";
import updates from "@tabler/icons/outline/cloud-download.svg?raw";
import exportSettings from "@tabler/icons/outline/download.svg?raw";
import importSettings from "@tabler/icons/outline/upload.svg?raw";
import about from "@tabler/icons/outline/info-square-rounded.svg?raw";
import shortcuts from "@tabler/icons/outline/keyboard.svg?raw";

/** Tabler starts each icon with an empty square that only keeps its size. */
const SIZE_SQUARE = "M0 0h24v24H0z";

/** The path data of an icon (24 × 24, drawn with lines); "" when it has none. */
export function iconPath(svg: string): string {
  return [...svg.matchAll(/<path\b[^>]*?\sd="([^"]+)"/g)]
    .map((m) => m[1])
    .filter((d) => d !== SIZE_SQUARE)
    .join(" ");
}

export const TILE_ICONS: Record<WindowName, string> = {
  racecontrol: iconPath(racecontrol),
  sectors: iconPath(sectors),
  crash: iconPath(crash),
  radar: iconPath(radar),
  moments: iconPath(moments),
  missed: iconPath(missed),
  battles: iconPath(battles),
  quali: iconPath(quali),
  potential: iconPath(potential),
  pits: iconPath(pits),
  tyres: iconPath(tyres),
  longruns: iconPath(longruns),
  crossover: iconPath(crossover),
  director: iconPath(director),
  driver: iconPath(driver),
};

/** The pages above the windows in the sidebar. */
export const PAGE_ICONS = {
  setup: iconPath(setup),
  sync: iconPath(sync),
  text: iconPath(text),
  lights: iconPath(bulb),
} as const;

/** The status line at the top. */
export const STATUS_ICONS = { ok: iconPath(check), off: iconPath(info), warn: iconPath(crash) } as const;

/** The small "move this window" button beside a driver window. */
export const MOVE_ICON = iconPath(move);

/** The links at the bottom of the window (set B, chosen 14 Dec 2026). */
export const FOOTER_ICONS = {
  updates: iconPath(updates),
  exportSettings: iconPath(exportSettings),
  importSettings: iconPath(importSettings),
  shortcuts: iconPath(shortcuts),
  about: iconPath(about),
} as const;
