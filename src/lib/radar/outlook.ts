// The "Rain outlook": the next three hours of rain at the circuit according to a
// weather model, from Open-Meteo (CC BY 4.0). Pure functions, covered by
// outlook.test.ts.

import type { Circuit } from "./circuits";

const HOST = "https://api.open-meteo.com";
const QUARTER = 900;
const HOUR = 3600;
/** Three hours of quarters. */
export const SLOTS = 12;
/** With less than an hour left, old data says too little to show. */
const MIN_SLOTS = 4;
/** Rain in a quarter from which it counts as rain (0.2 mm per hour). */
export const WET_MM = 0.05;

export function outlookUrl(circuit: Circuit): string {
  const { model } = circuit.forecast;
  const query = [
    `latitude=${circuit.lat.toFixed(4)}`,
    `longitude=${circuit.lon.toFixed(4)}`,
    "minutely_15=precipitation",
    // The first quarter returned is already over, hence one extra.
    `forecast_minutely_15=${SLOTS + 1}`,
    "hourly=precipitation_probability",
    "forecast_hours=6",
    "timeformat=unixtime",
    // The chance of rain only comes with Open-Meteo's own choice of models.
    `models=${model ? `best_match,${model}` : "best_match"}`,
  ];
  return `${HOST}/v1/forecast?${query.join("&")}`;
}

/** A value belongs to the period that ends at `end` (seconds). */
export type Point = { end: number; value: number | null };

export type Outlook = {
  /** Millimetres per quarter. */
  rain: Point[];
  /** Chance of rain in percent, per hour. */
  chance: Point[];
  /** The circuit's own model gave nothing, so this is the general forecast. */
  fallback: boolean;
};

type Block = Record<string, unknown> | undefined;

function series(block: Block, name: string): Point[] {
  const times = block?.time;
  const values = block?.[name];
  if (!Array.isArray(times) || !Array.isArray(values)) return [];
  return times.flatMap((end, i) => {
    if (typeof end !== "number" || !Number.isFinite(end)) return [];
    const value = values[i];
    return [{ end, value: typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : null }];
  });
}

const usable = (points: Point[]) => points.some((p) => p.value !== null);

export function parseOutlook(raw: unknown, model: string | null): Outlook | null {
  const body = raw as { minutely_15?: Block; hourly?: Block } | null;
  // With two models asked for, every name carries the model it came from.
  const general = model ? "_best_match" : "";
  const own = model ? series(body?.minutely_15, `precipitation_${model}`) : [];
  const fallback = model !== null && !usable(own);
  const rain = usable(own) ? own : series(body?.minutely_15, `precipitation${general}`);
  if (!usable(rain)) return null;
  return { rain, chance: series(body?.hourly, `precipitation_probability${general}`), fallback };
}

export type Intensity = "dry" | "light" | "moderate" | "heavy";

export function intensity(mm: number): Intensity {
  if (mm < WET_MM) return "dry";
  if (mm < 0.65) return "light";
  if (mm < 1.9) return "moderate";
  return "heavy";
}

/** Bar height from 0 to 1. A square root keeps drizzle visible next to a downpour. */
export function barHeight(mm: number): number {
  return mm < WET_MM ? 0 : Math.min(1, Math.max(0.2, Math.sqrt(mm / 4)));
}

export type Hour = { slots: number; chance: number | null };

export type OutlookView = {
  slots: Point[];
  /** The slots grouped by clock hour, with that hour's chance of rain. */
  hours: Hour[];
  from: number;
  until: number;
  /** Start of the first quarter with rain, or `null`. */
  rainFrom: number | null;
  raining: boolean;
  chance: number | null;
  incomplete: boolean;
};

/** What is still ahead at `nowMs`, or `null` when the data has run out. */
export function viewAt(outlook: Outlook, nowMs: number): OutlookView | null {
  const now = nowMs / 1000;
  const slots = outlook.rain.filter((p) => p.end > now).slice(0, SLOTS);
  if (slots.length < MIN_SLOTS) return null;
  const hours: Hour[] = [];
  let previous = 0;
  let chance: number | null = null;
  for (const slot of slots) {
    const hour = Math.ceil(slot.end / HOUR) * HOUR;
    if (hour === previous) hours[hours.length - 1].slots++;
    else {
      const value = outlook.chance.find((p) => p.end === hour)?.value ?? null;
      hours.push({ slots: 1, chance: value });
      if (value !== null) chance = Math.max(chance ?? 0, value);
      previous = hour;
    }
  }
  const wet = slots.find((p) => p.value !== null && p.value >= WET_MM);
  return {
    slots,
    hours,
    from: slots[0].end - QUARTER,
    until: slots[slots.length - 1].end,
    rainFrom: wet ? wet.end - QUARTER : null,
    raining: !!wet && wet.end - QUARTER <= now,
    chance,
    incomplete: slots.some((p) => p.value === null),
  };
}
