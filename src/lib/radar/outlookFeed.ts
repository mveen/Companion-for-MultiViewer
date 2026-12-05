// Keeps the rain outlook of one circuit up to date. Like the radar feed it does
// nothing without a target (window closed). Covered by outlookFeed.test.ts.

import type { Circuit } from "./circuits";
import { outlookUrl, parseOutlook, type Outlook } from "./outlook";

/** The models are recalculated every hour or slower; asking more often is waste. */
export const OUTLOOK_REFRESH_MS = 10 * 60_000;
export const OUTLOOK_RETRY_MS = 2 * 60_000;

export type OutlookDeps = {
  fetchJson: (url: string, signal: AbortSignal) => Promise<unknown>;
  schedule: (run: () => void, ms: number) => () => void;
  now: () => number;
};

export type OutlookState = {
  outlook: Outlook | null;
  /** When `outlook` arrived (ms). */
  fetchedAt: number | null;
  /** The last attempt failed; an older outlook stays. */
  failed: boolean;
};

const EMPTY: OutlookState = { outlook: null, fetchedAt: null, failed: false };

export function createOutlookFeed(deps: OutlookDeps, onChange: (state: OutlookState) => void) {
  let target: Circuit | null = null;
  let abort: AbortController | null = null;
  let cancelTimer: (() => void) | null = null;
  let state = EMPTY;

  function publish(next: OutlookState) {
    state = next;
    onChange(state);
  }

  async function refresh(circuit: Circuit) {
    const mine = new AbortController();
    abort = mine;
    let outlook: Outlook | null = null;
    try {
      outlook = parseOutlook(await deps.fetchJson(outlookUrl(circuit), mine.signal), circuit.forecast.model);
    } catch {
      // Reported below.
    }
    if (mine.signal.aborted) return;
    publish(outlook ? { outlook, fetchedAt: deps.now(), failed: false } : { ...state, failed: true });
    cancelTimer = deps.schedule(() => void refresh(circuit), outlook ? OUTLOOK_REFRESH_MS : OUTLOOK_RETRY_MS);
  }

  return {
    /** `null` stops everything. Another circuit never shows the previous one's rain. */
    setTarget(next: Circuit | null) {
      if (target?.key === next?.key) return;
      abort?.abort();
      cancelTimer?.();
      cancelTimer = null;
      target = next;
      publish(EMPTY);
      if (next) void refresh(next);
    },
  };
}
