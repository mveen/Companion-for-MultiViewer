// What every window needs: the latest data from the Rust core.
// Each window is its own web page, so each gets its own instance of this store.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { SectorOverview } from "./sectors";
import type { TrackState } from "./tone";

export type Snapshot = { track: TrackState; trackMessage: string; session: string };
export type Connection =
  | { kind: "waitingForSession" | "connected" }
  | { kind: "disconnected"; reason: string };
export type RaceControlMessage = {
  utc: string;
  lap: number | null;
  category: string;
  message: string;
  flag: string | null;
  scope: string | null;
  sector: number | null;
};
type Shared = {
  connection: Connection | null;
  snapshot: Snapshot | null;
  raceControl: RaceControlMessage | null;
  sectors: SectorOverview | null;
};

/** How long a new race control message counts as "fresh" (shown at full strength). */
export const FRESH_MS = 15_000;

class Live {
  connection = $state<Connection | null>(null);
  snapshot = $state<Snapshot | null>(null);
  raceControl = $state<RaceControlMessage | null>(null);
  sectors = $state<SectorOverview | null>(null);
  /** True for FRESH_MS after a new race control message arrives. */
  raceControlFresh = $state(false);
  #freshTimer: ReturnType<typeof setTimeout> | undefined;

  #markFresh(isNew: boolean) {
    clearTimeout(this.#freshTimer);
    this.raceControlFresh = isNew;
    if (isNew) {
      this.#freshTimer = setTimeout(() => (this.raceControlFresh = false), FRESH_MS);
    }
  }

  /** Starts listening. Returns a function that stops again. */
  start(): () => void {
    let alive = true;
    let stop: Array<() => void> = [];

    (async () => {
      const unlisten = await Promise.all([
        listen<Connection>("connection", (e) => {
          this.connection = e.payload;
        }),
        listen<Snapshot | null>("snapshot", (e) => {
          this.snapshot = e.payload;
        }),
        listen<RaceControlMessage | null>("raceControl", (e) => {
          this.raceControl = e.payload;
          this.#markFresh(e.payload !== null);
        }),
        listen<SectorOverview | null>("sectors", (e) => {
          this.sectors = e.payload;
        }),
      ]);
      if (!alive) {
        unlisten.forEach((fn) => fn());
        return;
      }
      stop = unlisten;

      // A window that has just opened asks once for the last known state.
      const current = await invoke<Shared>("current_state");
      if (this.connection === null) {
        this.connection = current.connection;
        this.snapshot = current.snapshot;
        this.raceControl = current.raceControl;
        this.sectors = current.sectors;
      }
    })();

    return () => {
      alive = false;
      clearTimeout(this.#freshTimer);
      stop.forEach((fn) => fn());
    };
  }
}

export const live = new Live();
