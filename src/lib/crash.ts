// What the crash window shows. Pure functions, covered by crash.test.ts.

export type Crash = {
  /** Increases with every new alert; a new id means "flash". */
  id: number;
  number: string;
  name: string;
  tla: string;
  /** Team colour as #RRGGBB. */
  color: string;
};

const HEX_COLOR = /^#[0-9a-fA-F]{6}$/;

/** Only a plain #RRGGBB colour ends up in a style; anything else becomes grey. */
export function safeColor(value: unknown): string {
  return typeof value === "string" && HEX_COLOR.test(value) ? value : "#808080";
}

/** Turns whatever arrives from the Rust core into a clean list. Never throws. */
export function normalizeCrashes(raw: unknown): Crash[] {
  if (!Array.isArray(raw)) return [];
  const result: Crash[] = [];
  for (const item of raw) {
    if (typeof item !== "object" || item === null) continue;
    const entry = item as Record<string, unknown>;
    const id = entry.id;
    const name = typeof entry.name === "string" ? entry.name.trim() : "";
    if (typeof id !== "number" || !Number.isFinite(id) || name === "") continue;
    if (result.some((c) => c.id === id)) continue;
    result.push({
      id,
      number: typeof entry.number === "string" ? entry.number : "",
      name,
      tla: typeof entry.tla === "string" ? entry.tla : "",
      color: safeColor(entry.color),
    });
  }
  return result;
}

/** One made-up driver, shown while the window is being positioned. */
export function exampleCrashes(label: string): Crash[] {
  return [{ id: -1, number: "", name: label, tla: "", color: "#808080" }];
}

/**
 * "Max VERSTAPPEN" -> first name "Max", last name "VERSTAPPEN". The last name starts at the first
 * word in capitals; a name without a first name (for example "RUS") is all last name.
 */
export function splitName(name: string): { first: string; last: string } {
  const words = name.trim().split(/\s+/).filter(Boolean);
  const capitals = (word: string) => /[A-Z]/.test(word) && word === word.toUpperCase();
  const at = words.findIndex(capitals);
  if (at <= 0) return { first: "", last: words.join(" ") };
  return { first: words.slice(0, at).join(" "), last: words.slice(at).join(" ") };
}
