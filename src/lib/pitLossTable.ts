// The pit loss per circuit as the settings show it: for every circuit Companion
// knows, what a normal stop costs and what a stop under the Virtual Safety Car
// costs, and where each value comes from. Uses `stopCost` itself, so the table
// always shows the numbers the windows use before stops are measured in the race.
import { PIT_LOSS_BY_CIRCUIT } from "./pitLossHistory";
import { CIRCUITS } from "./radar/circuits";
import { stopCost } from "./safetyCar";
import type { Settings } from "./settings";

/** Fewer stops than this in the history: the value is shown as "little data". */
export const FEW_STOPS = 20;

/** Circuits with a pit loss history that the rain radar list does not name. */
const OTHER_NAMES: Readonly<Record<number, string>> = { 12: "Sepang" };

export type NormalSource = "own" | "data" | "few" | "default";
export type VscSource = "own" | "data" | "share";

export type PitLossRow = {
  key: number;
  name: string;
  normal: number;
  normalSource: NormalSource;
  /** The history behind the normal value (also when the user's own value is used). */
  history: { seconds: number; stops: number; from: number; to: number } | null;
  vsc: number;
  vscSource: VscSource;
  /** VSC stops measured at this circuit, when `vscSource` is "data". */
  vscStops: number;
  /** The user typed in a value for this circuit. */
  own: boolean;
};

type Needed = Pick<Settings, "pitLoss" | "pitLossOwn" | "scLossShare" | "vscLossShare">;

export function circuitName(key: number): string {
  return CIRCUITS.find((c) => c.key === key)?.name ?? OTHER_NAMES[key] ?? `#${key}`;
}

/** Every circuit: the calendar order of the circuit list first, then any others with data or own values. */
export function pitLossRows(settings: Needed): PitLossRow[] {
  const keys: number[] = [];
  const add = (key: number) => Number.isInteger(key) && !keys.includes(key) && keys.push(key);
  CIRCUITS.forEach((c) => add(c.key));
  Object.keys(PIT_LOSS_BY_CIRCUIT).map(Number).forEach(add);
  Object.keys(settings.pitLossOwn).map(Number).forEach(add);

  return keys.map((key) => {
    const cost = stopCost(null, settings, key, "virtualSafetyCar");
    const known = PIT_LOSS_BY_CIRCUIT[key];
    const ownValues = settings.pitLossOwn[String(key)];
    const normalSource: NormalSource =
      cost.normal.source === "own" ? "own" : !known ? "default" : known.stops < FEW_STOPS ? "few" : "data";
    const vscSource: VscSource = cost.nowSource === "own" ? "own" : cost.nowSource === "circuit" ? "data" : "share";
    return {
      key,
      name: circuitName(key),
      normal: cost.normal.seconds,
      normalSource,
      history: known ? { seconds: known.seconds, stops: known.stops, from: known.from, to: known.to } : null,
      vsc: cost.now,
      vscSource,
      vscStops: cost.nowStops,
      own: !!ownValues && (ownValues.normal !== null || ownValues.vsc !== null),
    };
  });
}

/** What a circuit without any data costs: the setting, and the VSC share of it. */
export function unknownCircuit(settings: Needed): { normal: number; vsc: number } {
  const cost = stopCost(null, { ...settings, pitLossOwn: {} }, null, "virtualSafetyCar");
  return { normal: cost.normal.seconds, vsc: cost.now };
}

/** The user's values for one circuit after changing one of the two; null = back to the data. */
export function withOwn(
  all: Settings["pitLossOwn"],
  key: number,
  part: "normal" | "vsc",
  value: number | null,
): Settings["pitLossOwn"] {
  const next = { ...all };
  const old = next[String(key)];
  const entry = { normal: old?.normal ?? null, vsc: old?.vsc ?? null, [part]: value };
  if (entry.normal === null && entry.vsc === null) delete next[String(key)];
  else next[String(key)] = entry;
  return next;
}

export function withoutOwn(all: Settings["pitLossOwn"], key: number): Settings["pitLossOwn"] {
  const next = { ...all };
  delete next[String(key)];
  return next;
}
