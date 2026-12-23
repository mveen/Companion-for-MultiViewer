// The parts of the phone's connection that need no browser; covered by phone.test.ts.
import type { MessageKey } from "../i18n/core";
import type { Reason } from "../director";

/** Everything the phone may ask for; the same list as `Act` in src-tauri/src/phone.rs. */
export type Act =
  | { do: "pauseAll" | "back" | "forward" | "skipRedFlag" | "return" | "away" | "directorNext" }
  | { do: "jump"; at: number; before: number }
  | { do: "directorHold"; on: boolean };

export type Answer = { ok: true; detail: string | null } | { ok: false; error: string };

/** What the Director window tells the phone. */
export type DirectorState = {
  tla: string;
  colour: string;
  reason: Reason | null;
  held: boolean;
  canNext: boolean;
};

/** What the phone remembers itself, next to the language. */
export type Saved = { key: string; driver: string; awake: boolean };

const isKey = (text: string) => /^[0-9a-f]{64}$/.test(text);

/** The key from the address of the QR code ("#…"); "" when there is none. */
export function keyFrom(hash: string): string {
  const key = hash.replace(/^#/, "");
  return isKey(key) ? key : "";
}

export function parseSaved(text: string | null): Saved {
  let raw: Record<string, unknown> = {};
  try {
    raw = (JSON.parse(text ?? "{}") as Record<string, unknown> | null) ?? {};
  } catch {
    /* damaged: start over */
  }
  return {
    key: typeof raw.key === "string" && isKey(raw.key) ? raw.key : "",
    driver: typeof raw.driver === "string" && /^\d{1,3}$/.test(raw.driver) ? raw.driver : "",
    awake: raw.awake !== false,
  };
}

/** Cuts a stream of text into lines of JSON; a piece can end halfway a line. */
export class Lines {
  #rest = "";

  push(text: string): { event: string; payload: unknown }[] {
    const lines = (this.#rest + text).split("\n");
    this.#rest = lines.pop() ?? "";
    return lines.flatMap((line) => {
      if (!line) return [];
      try {
        const { event, payload } = JSON.parse(line) as { event?: unknown; payload?: unknown };
        return typeof event === "string" ? [{ event, payload }] : [];
      } catch {
        return [];
      }
    });
  }
}

export function parseDirector(raw: unknown): DirectorState | null {
  if (typeof raw !== "object" || raw === null) return null;
  const r = raw as Record<string, unknown>;
  const reason = r.reason as Reason | null | undefined;
  return {
    tla: typeof r.tla === "string" ? r.tla : "",
    colour: typeof r.colour === "string" ? r.colour : "",
    reason: typeof reason?.key === "string" ? reason : null,
    held: r.held === true,
    canNext: r.canNext === true,
  };
}

/** The text for an error of the core, and whether the code itself has to be named. */
export function errorKey(code: string, texts: object): { key: MessageKey; params?: { detail: string } } {
  if (code === "network") return { key: "phone.noAnswer" };
  const key = `shortcuts.error.${code}`;
  return key in texts && code !== "other" ? { key: key as MessageKey } : { key: "shortcuts.error.other", params: { detail: code } };
}
