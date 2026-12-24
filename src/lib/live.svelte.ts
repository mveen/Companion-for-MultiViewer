// What every window needs: the latest data from the Rust core.
// Each window is its own web page, so each gets its own instance of this store.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { normalizeCrashes } from "./crash";
import { NO_AWAY, normalizeAway } from "./missed";
import type { AwayStatus, CarPositions, ConnectionState, CrashAlert, DataIssue, DisplayMessage, Field, Moment, PitBoard, Quali, SectorOverview, SessionType, Shared, Snapshot, SyncStatus, TrackShape, TyreBoard, WeekendBoard } from "./coreTypes";

/** One function for every part of the last known state, and for the events that are not in it. */
type Handlers = { [Part in keyof Shared]: (payload: Shared[Part]) => void } & {
  raceControl: (payload: DisplayMessage) => void;
  sync: (payload: SyncStatus) => void;
  away: (payload: unknown) => void;
};

class Live {
  connection = $state<ConnectionState | null>(null);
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
  /** Racing number of the driver you clicked: he lights up in every window. */
  clicked = $state<string | null>(null);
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
  sessionType = $state.raw<SessionType | null>(null);
  /** What MultiViewer no longer delivers as expected (raw; see configView.readDataIssues). */
  dataIssues = $state.raw<DataIssue[]>([]);
  /** The session goes on, but the data no longer changes: what the windows show may be old. */
  readonly stalled = $derived(this.dataIssues.includes("stalled"));
  #raceControlHandlers = new Set<(message: DisplayMessage) => void>();
  /** Cars that seem to have crashed and are still on screen (oldest first). */
  crashes = $state<CrashAlert[]>([]);

  /** Calls `handler` for every NEW race control message. Returns a function that stops again. */
  onRaceControl(handler: (message: DisplayMessage) => void): () => void {
    this.#raceControlHandlers.add(handler);
    return () => this.#raceControlHandlers.delete(handler);
  }

  /** What each event of the core changes here. */
  readonly #handlers: Handlers = {
    connection: (payload: ConnectionState | null) => {
      this.connection = payload;
    },
    snapshot: (payload: Snapshot | null) => {
      this.snapshot = payload;
    },
    raceControl: (payload: DisplayMessage) => {
      this.#raceControlHandlers.forEach((handler) => handler(payload));
    },
    sectors: (payload: SectorOverview | null) => {
      this.sectors = payload;
    },
    remaining: (payload: number | null) => {
      this.remaining = payload;
    },
    circuit: (payload: number | null) => {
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
    pits: (payload: PitBoard | null) => {
      this.pits = payload;
    },
    tyres: (payload: TyreBoard | null) => {
      this.tyres = payload;
    },
    weekend: (payload: WeekendBoard | null) => {
      this.weekend = payload;
    },
    sessionType: (payload: SessionType | null) => {
      this.sessionType = payload;
    },
    dataIssues: (payload: DataIssue[]) => {
      this.dataIssues = payload;
    },
    clicked: (payload: string | null) => {
      this.clicked = payload;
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
    if (Object.hasOwn(this.#handlers, event)) this.#handlers[event as keyof Handlers](payload as never);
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
      this.trackShape ??= current.trackShape;
      this.positions ??= current.positions;
      if (this.connection === null) {
        this.connection = current.connection;
        this.snapshot = current.snapshot;
        this.sectors = current.sectors;
        this.remaining = current.remaining;
        this.crashes = normalizeCrashes(current.crashes);
        this.dataIssues = current.dataIssues;
      }
      this.field ??= current.field;
      this.quali ??= current.quali;
      if (this.moments.length === 0) this.moments = current.moments;
      this.pits ??= current.pits;
      this.tyres ??= current.tyres;
      this.weekend ??= current.weekend;
      this.sessionType ??= current.sessionType;
      this.clicked ??= current.clicked;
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
