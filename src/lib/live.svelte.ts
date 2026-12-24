// What every window needs: the latest data from the Rust core.
// Each window is its own web page, so each gets its own instance of this store.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { DriverTag } from "./rcm";
import type { Field, Moment, SyncStatus } from "./race";
import type { Quali } from "./quali";
import type { MessageKind } from "./rcmIcons";
import { normalizeCrashes, type Crash } from "./crash";
import type { PitBoard } from "./pits";
import type { TyreBoard } from "./tyres";
import type { WeekendBoard } from "./weekend";
import type { SectorOverview } from "./sectors";
import type { CarPositions, TrackShape } from "./trackMap";
import type { TrackState } from "./tone";
import { NO_AWAY, normalizeAway, type AwayStatus } from "./missed";

export type Snapshot = {
  track: TrackState;
  trackMessage: string;
  session: string;
  /** Safety Car, and race control said "SAFETY CAR IN THIS LAP". */
  safetyCarEnding?: boolean;
};
export type Connection =
  | { kind: "waitingForSession" | "connected" }
  | { kind: "disconnected"; reason: string };
/** A race control message ready to show (already filtered by the core). */
export type RaceControlMessage = {
  utc: string;
  lap: number | null;
  message: string;
  kind: MessageKind;
  drivers: DriverTag[];
};
type Shared = {
  connection: Connection | null;
  snapshot: Snapshot | null;
  sectors: SectorOverview | null;
  crashes: Crash[];
  remaining: number | null;
  circuit: number | null;
  trackShape?: TrackShape | null;
  positions?: CarPositions | null;
  field: Field | null;
  moments: Moment[];
  quali: Quali | null;
  pits: PitBoard | null;
  tyres: TyreBoard | null;
  weekend: WeekendBoard | null;
  /** The core sends its fields in camelCase (serde rename_all). */
  sessionType?: unknown;
  dataIssues?: unknown;
};

class Live {
  connection = $state<Connection | null>(null);
  snapshot = $state<Snapshot | null>(null);
  sectors = $state<SectorOverview | null>(null);
  /** Remaining session time in seconds; null while unknown. */
  remaining = $state<number | null>(null);
  /** F1 key of the session's circuit; stays after the session ends. */
  circuit = $state<number | null>(null);
  /** Shape of the session's circuit; null while unknown (circuits.rs). */
  trackShape = $state.raw<TrackShape | null>(null);
  /** Where the cars are, only while the sector overview asks for them (positions.rs). */
  positions = $state.raw<CarPositions | null>(null);
  field = $state.raw<Field | null>(null);
  moments = $state.raw<Moment[]>([]);
  /** During qualifying, and in practice for the Potential window (`practice`). */
  quali = $state.raw<Quali | null>(null);
  pits = $state.raw<PitBoard | null>(null);
  /** Tyre wear per driver (tyres.rs). */
  tyres = $state.raw<TyreBoard | null>(null);
  /** Long runs from practice and the tyre sets of the weekend (weekend.rs). */
  weekend = $state.raw<WeekendBoard | null>(null);
  sync = $state.raw<SyncStatus | null>(null);
  /** "Step away" / "I'm back" (see missed.ts). */
  away = $state.raw<AwayStatus>(NO_AWAY);
  /** Which kind of session MultiViewer shows, and which one exactly (see configView.readSessionType). */
  sessionType = $state.raw<unknown>(null);
  /** What MultiViewer no longer delivers as expected (raw; see configView.readDataIssues). */
  dataIssues = $state.raw<unknown>([]);
  #raceControlHandlers = new Set<(message: RaceControlMessage) => void>();
  /** Cars that seem to have crashed and are still on screen (oldest first). */
  crashes = $state<Crash[]>([]);

  /** Calls `handler` for every NEW race control message. Returns a function that stops again. */
  onRaceControl(handler: (message: RaceControlMessage) => void): () => void {
    this.#raceControlHandlers.add(handler);
    return () => this.#raceControlHandlers.delete(handler);
  }

  /** What each event of the core changes here. */
  readonly #handlers: Record<string, (payload: never) => void> = {
    connection: (payload: Connection) => {
      this.connection = payload;
    },
    snapshot: (payload: Snapshot | null) => {
      this.snapshot = payload;
    },
    raceControl: (payload: RaceControlMessage) => {
      this.#raceControlHandlers.forEach((handler) => handler(payload));
    },
    sectors: (payload: SectorOverview | null) => {
      this.sectors = payload;
    },
    remaining: (payload: number | null) => {
      this.remaining = payload;
    },
    circuit: (payload: number) => {
      this.circuit = payload;
    },
    trackShape: (payload: TrackShape | null) => {
      this.trackShape = payload;
    },
    positions: (payload: CarPositions | null) => {
      this.positions = payload;
    },
    field: (payload: Field | null) => {
      this.field = payload;
    },
    quali: (payload: Quali | null) => {
      this.quali = payload;
    },
    moments: (payload: Moment[]) => {
      this.moments = payload;
    },
    pits: (payload: PitBoard) => {
      this.pits = payload;
    },
    tyres: (payload: TyreBoard | null) => {
      this.tyres = payload;
    },
    weekend: (payload: WeekendBoard | null) => {
      this.weekend = payload;
    },
    sessionType: (payload: unknown) => {
      this.sessionType = payload;
    },
    dataIssues: (payload: unknown) => {
      this.dataIssues = payload;
    },
    sync: (payload: SyncStatus) => {
      this.sync = payload;
    },
    away: (payload: unknown) => {
      this.away = normalizeAway(payload);
    },
    crashes: (payload: unknown) => {
      this.crashes = normalizeCrashes(payload);
    },
  };

  /** Takes in one event, also from elsewhere than Tauri: the phone gets them over the network. */
  receive(event: string, payload: unknown) {
    if (Object.hasOwn(this.#handlers, event)) this.#handlers[event](payload as never);
  }

  /** Starts listening. Returns a function that stops again. */
  start(): () => void {
    let alive = true;
    let stop: Array<() => void> = [];

    (async () => {
      const unlisten = await Promise.all(Object.keys(this.#handlers).map((event) => listen(event, (e) => this.receive(event, e.payload))));
      if (!alive) {
        unlisten.forEach((fn) => fn());
        return;
      }
      stop = unlisten;

      // A window that has just opened asks once for the last known state.
      const [current, sync, away] = await Promise.all([
        invoke<Shared>("current_state"),
        invoke<SyncStatus>("sync_status"),
        invoke<unknown>("away_status"),
      ]);
      this.circuit ??= current.circuit;
      this.trackShape ??= current.trackShape ?? null;
      this.positions ??= current.positions ?? null;
      if (this.connection === null) {
        this.connection = current.connection;
        this.snapshot = current.snapshot;
        this.sectors = current.sectors;
        this.remaining = current.remaining;
        this.crashes = normalizeCrashes(current.crashes);
        this.dataIssues = current.dataIssues ?? [];
      }
      this.field ??= current.field;
      this.quali ??= current.quali ?? null;
      if (this.moments.length === 0) this.moments = current.moments ?? [];
      this.pits ??= current.pits ?? null;
      this.tyres ??= current.tyres ?? null;
      this.weekend ??= current.weekend ?? null;
      this.sessionType ??= current.sessionType ?? null;
      this.sync ??= sync;
      if (this.away.state === "off") this.away = normalizeAway(away);
    })().catch((e) => console.error("could not follow the live data", e));

    return () => {
      alive = false;
      stop.forEach((fn) => fn());
    };
  }
}

export const live = new Live();
