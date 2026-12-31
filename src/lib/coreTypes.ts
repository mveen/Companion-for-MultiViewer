// What the core and the windows send each other. Made from the Rust types by `npm run types`
// (src-tauri/src/ts_types.rs): change those, not this file.

/** Everything a phone may have done. */
export type Act = { "do": "pauseAll" } | { "do": "back" } | { "do": "forward" } | { "do": "skipRedFlag" } | { "do": "return" } | { "do": "away" } | { "do": "jump", at: number, before: number, } | { "do": "directorHold", on: boolean, } | { "do": "directorNext" } | { "do": "click", number: string, };

export type AwayState = "off" | "away" | "back";

export type AwayStatus = {
  state: AwayState,
  /** Track time (ms since 1970) when leaving. */
  since: number | null, sinceLap: number | null,
  /** Track time when returning. */
  until: number | null, untilLap: number | null,
  /** Clock of the Mac when leaving (ms since 1970), for "away at 21:42". */
  markedAt: number | null,
  /** Clock of the Mac when returning. */
  backAt: number | null, before: Array<Place>, after: Array<Place>,
  /**
   * The moments (messages, stationary cars, overtakes) from the period, recorded
   * on return: that way they stay in the list when you rewind to one of them.
   */
  moments: Array<Moment>,
  /** All pit stops up to the return; the windows pick those from the period. */
  stops: Array<PitStop>,
};

export type BridgeInfo = { name: string, model: string, address: string, };

export type Car = {
  number: string, tla: string, name: string, team: string, colour: string, position: number,
  /** Seconds to the car ahead; `null` for the leader or when a lap down. */
  gap: number | null,
  /** Seconds behind the leader; `null` for the leader and for anyone a lap down. */
  gapToLeader: number | null, laps: number, inPit: boolean, out: boolean,
  /**
   * Stationary on the track (crash detection), even if F1 does not report the car as
   * stopped yet.
   */
  stopped: boolean, compound: string, tyreAge: number | null,
  /** Last official lap time in seconds (`LastLapTime`). */
  lastLap: number | null, history: Array<LapGap>,
  /** The most recently completed sectors, oldest first. */
  sectors: Array<SectorRun>,
};

export type CarPosition = { number: string, x: number, y: number, };

/** All cars at one moment. */
export type CarPositions = {
  /** Track time of the measurement (ms since 1970). */
  at: number, cars: Array<CarPosition>,
};

/** State of the connection to MultiViewer. */
export type ConnectionState = { "kind": "waitingForSession" } | { "kind": "connected" } | { "kind": "disconnected", reason: string, };

/** One alert as the window shows it. */
export type CrashAlert = {
  /** Increasing number; the window recognises a new alert by it. */
  id: number, number: string, name: string, tla: string,
  /** Team colour as `#RRGGBB`. */
  color: string,
};

/**
 * A part that is missing or has an unexpected form. The names go to the settings window
 * unchanged (translation keys).
 */
export type DataIssue = "query" | "trackStatus" | "sessionStatus" | "sessionInfo" | "drivers" | "timing" | "carData" | "raceControl" | "timingStats" | "clock" | "stalled";

export type DirectorCut = {
  tla: string,
  /** How long the switch took, in milliseconds. */
  ms: number,
  /** Seconds the new player was seeked to catch up (0 = not needed or live). */
  seeked: number,
};

/** A button for the Director on the phone, as the Director window gets it. */
export type DirectorRemote = { "hold": boolean } | { "next": boolean };

export type DirectorScreen = {
  id: string, tla: string,
  /** This is the Director's screen. */
  director: boolean,
  /** Is on a desktop that can be seen now. */
  onScreen: boolean,
};

/** A message as the race control window shows it. */
export type DisplayMessage = { utc: string, lap: number | null, message: string, kind: MessageKind, drivers: Array<DriverTag>, };

export type DriverChoice = { number: string, text: string, };

export type DriverGroup = { team: string, cars: Array<DriverChoice>, };

/**
 * "Switch driver" for a My driver window: the drivers per team, like
 * "Switch Stream" in MultiViewer. The page supplies the list.
 */
export type DriverMenu = {
  title: string,
  /** Racing number of the driver shown now; empty if there is none. */
  current: string, groups: Array<DriverGroup>,
};

export type DriverPicked = { label: string, number: string, };

/** A driver mentioned in a message, with the team colour from MultiViewer. */
export type DriverTag = {
  number: string, tla: string,
  /** Team colour as "#RRGGBB". */
  colour: string,
};

export type DriverWeekend = {
  number: string, tla: string, name: string, team: string,
  /** Without "#", as F1 sends it. */
  colour: string, runs: Array<LongRun>,
};

export type Duel = {
  id: string,
  /** Stopped first. */
  attacker: DuelDriver,
  /** Was driving directly ahead. */
  defender: DuelDriver,
  /** On the lap before the first stop, like `DuelLap::gap`. */
  gapBefore: number, laps: Array<DuelLap>, status: DuelStatus,
  /** Time gained by the attacker (positive = gained). */
  gain: number | null,
};

export type DuelDriver = { number: string, tla: string, name: string, colour: string, lap: number | null, compound: string, };

export type DuelLap = {
  lap: number,
  /** Seconds; positive = the attacker is ahead. */
  gap: number,
};

export type DuelStatus = "waiting" | "worked" | "failed" | "stayedOut";

export type Field = {
  /** Race or sprint: only then do gaps and battles have a meaning. */
  race: boolean, lap: number | null, totalLaps: number | null,
  /** Sorted by position. */
  cars: Array<Car>,
};

/** A lap that was just completed. */
export type FinishedLap = {
  /** The official time, as soon as F1 gives it. */
  time: number | null, sectors: [number | null, number | null, number | null], toBeat: [number | null, number | null, number | null], minis: [Array<Mini>, Array<Mini>, Array<Mini>],
  /** The position before this lap counted. */
  from: number,
};

/** A sector where a flag is waving now. Sectors that are not in the list are clear. */
export type FlaggedSector = { sector: number, flag: SectorFlag, };

/** What a font is used for (`src/lib/ownFonts.ts`). */
export type FontRole = "names" | "text" | "digits";

/** A Bridge we found. */
export type FoundBridge = { id: string, address: string, };

/** What went wrong. The texts are under `lights.error.*` in the translations. */
export type HueError = "unreachable" | "certificate" | "linkButton" | "refused" | "gone" | "address" | "notHue" | "notPaired" | "other";

/** A room or zone from the Hue app. */
export type HueRoom = {
  /** `grouped_light`: all lights of the room in one command. */
  id: string, name: string, zone: boolean, scenes: Array<HueScene>,
};

export type HueScene = { id: string, name: string, smart: boolean, };

/** What belongs to a jump, for the log. */
export type JumpLabel = { text: string, lap: number | null, tag: string | null, };

/** The gap on starting a lap. */
export type LapGap = {
  lap: number, gap: number | null,
  /** Racing number of the car directly ahead. */
  ahead: string,
  /** Safety Car, VSC, red flag or pit visit during this lap. */
  disturbed: boolean,
  /** Official lap time of this lap in seconds, if there is one. */
  time: number | null,
  /** Tyre compound this lap was driven on. */
  compound: string,
};

export type LeaderGap = {
  number: string,
  /** Seconds behind the leader; `null` if they are a lap down or unknown. */
  gap: number | null,
};

/** The light we return to. */
export type LightBase = { "kind": "scene", id: string, smart: boolean, } | { "kind": "colour", colour: string, brightness: number, } | { "kind": "off" };

/** What happens in one situation. */
export type LightRule = {
  on: boolean,
  /** `#rrggbb`. */
  colour: string,
  /** 1 to 100. */
  brightness: number,
  /** As long as the situation lasts; otherwise `seconds`. Does not count for a moment. */
  hold: boolean, seconds: number,
};

/** The settings, as the settings window sends them. */
export type LightsConfig = {
  enabled: boolean,
  /** `grouped_light` of the chosen room or zone. */
  group: string,
  /** `null`: not chosen yet. */
  base: LightBase | null, rules: { [key in Situation]?: LightRule },
};

/** What the settings window shows. The key is deliberately not in it. */
export type LightsStatus = {
  bridge: BridgeInfo | null,
  /** `null`: the last command worked (or there was none yet). */
  error: HueError | null,
  /** What Companion has on now; `null` if the light is yours. */
  showing: Showing | null,
};

export type LongRun = {
  /** Name of the session as F1 writes it ("Practice 2"). */
  session: string, compound: string, new: boolean | null,
  /** Age of the set at the start of the run (including laps from earlier sessions). */
  startAge: number | null, laps: Array<RunLap>,
  /** Laps that count. */
  count: number,
  /** Average of the counting laps, after fuel correction. */
  average: number,
  /** Seconds per lap slower because of wear (after fuel correction). */
  wear: number | null,
};

/** Kind of Race Control message; determines which icon the window shows. */
export type MessageKind = "flagBlackOrange" | "flagBlackWhite" | "standingStart" | "rollingStart" | "extraFormationLap" | "incidentNoted" | "incidentUnderInvestigation" | "incidentNoFurtherInvestigation" | "incidentNoFurtherAction" | "incidentInvestigationAfterSession" | "lapTimeDeleted" | "offTrack" | "spun" | "missedApex" | "carStopped" | "gripLow" | "gripSlippery" | "gripNormal" | "timePenalty" | "penaltyServed" | "stopGoPenalty" | "driveThroughPenalty" | "trackTestCompleted" | "sessionResume" | "sessionStartDelayed" | "sessionDurationChanged" | "correction" | "weather" | "pitEntryOpen" | "pitEntryClosed" | "pitExitOpen" | "pitExitClosed" | "safetyCarPitLane" | "safetyCarStartFinish" | "drsEnabled" | "drsDisabled" | "overtakeEnabled" | "overtakeDisabled" | "lappedCarsMayOvertake" | "lappedCarsMayNotOvertake" | "marshalsOnTrack" | "other";

/** A mini sector of the lap in progress, as F1 colours it. */
export type Mini = "none" | "slower" | "own" | "best";

/** Something to scrub back to. */
export type Moment = {
  id: string,
  /** Track time in milliseconds since 1970. */
  at: number, lap: number | null, tag: MomentTag, text: string,
  /** Seen by the app itself (stationary car), not reported by Race Control. */
  detected: boolean, drivers: Array<DriverTag>,
  /** For an overtake: the place that the overtaking car gained. */
  position?: number,
};

export type MomentTag = "stop" | "flag" | "safetyCar" | "check" | "penalty" | "served" | "overtake" | "other";

/** Seconds of penalty that a car still has to serve. */
export type OpenPenalty = { number: string, seconds: number, };

export type OpenedBackup = { name: string, text: string, };

/** A window was shown or hidden (event `overlay-visibility`). */
export type OverlayVisibility = { label: string, visible: boolean, };

export type OwnFont = {
  /** Name of the file it came from, without the extension. */
  name: string,
  /** The file itself, in base64. */
  data: string,
};

export type PhoneDoor = {
  interface: string, address: string,
  /** Path for an SVG, and the number of squares per side. */
  qr: string, size: number,
};

/** Why the web server for the phone does not run. */
export type PhoneError = "port";

/**
 * What the settings window shows. The QR code contains the key; only that window may
 * ask for it.
 */
export type PhoneStatus = { enabled: boolean, error: PhoneError | null, phones: number, addresses: Array<PhoneDoor>, };

export type PitBoard = {
  /** Oldest first. */
  stops: Array<PitStop>,
  /** Oldest first. */
  duels: Array<Duel>, loss: PitLoss,
  /** Current gap to the leader for each car, for "if they stop now". */
  leaderGaps: Array<LeaderGap>,
  /** Time penalties still to be served, one row per car. */
  penalties: Array<OpenPenalty>,
  /**
   * Track time (ms, player clock) of this measurement, only as long as someone is in the
   * pit lane: for the running stopwatch. Otherwise empty, so that the board is not sent
   * again with every measurement.
   */
  now: number | null,
};

export type PitLoss = {
  /** Median of the clean stops; `null` as long as there are too few. */
  seconds: number | null, stops: number,
};

export type PitStop = {
  id: string, number: string, tla: string, name: string, colour: string,
  /** The lap on which the car entered the pits. */
  lap: number,
  /** Track time (ms since 1970) on entering, if the player clock was known. */
  at: number | null,
  /** Seconds from pit entry to pit exit. */
  pitLane: number | null,
  /** `pit_lane` comes from F1 itself, not from our own measurement. */
  official: boolean,
  /** Stationary time, only if F1 passes it on. */
  stationary: number | null, compoundBefore: string, ageBefore: number | null, compoundAfter: string, newAfter: boolean | null, positionBefore: number | null, positionAfter: number | null,
  /** Gap to the leader just before entering, for "comes back around Pn". */
  gapBefore: number | null,
  /** Safety Car, VSC or red flag during the stop: cheaper than normal. */
  neutralised: boolean, stage: Stage,
  /**
   * Time lost relative to the leader, from the lap before the stop until after the out
   * lap. Only for a clean stop.
   */
  loss: number | null,
  /**
   * Start from the pit lane: the car left the pits before anyone had completed lap 1. Not
   * a real stop; does not count for times, loss or undercut.
   */
  pitLaneStart: boolean,
  /** Seconds of time penalty served in this stop, on top of a normal one. */
  penalty: number | null,
};

/** A car's place at the moment of leaving or returning. */
export type Place = { number: string, tla: string, colour: string, position: number, out: boolean, };

/** A window was unlocked or locked (event `placing-changed`). */
export type PlacingChanged = { label: string, placing: boolean, };

export type Quali = {
  /** 1, 2 or 3. */
  part: number | null,
  /** This many cars go through to the next part; `null` in Q3. */
  through: number | null,
  /** Sorted by position, without the cars that were knocked out earlier. */
  cars: Array<QualiCar>,
  /**
   * The cars that were knocked out in an earlier part, by position (Potential shows them
   * dimmed).
   */
  out: Array<QualiCar>,
  /** The player is paused: the lap times then do not run on. */
  paused: boolean,
  /** Free practice: no parts and no knockout board, only for Potential. */
  practice: boolean,
};

export type QualiCar = {
  number: string, tla: string,
  /** Surname in capitals, or the abbreviation. */
  name: string, colour: string, position: number,
  /** Best lap time in this part, in seconds. */
  best: number | null,
  /** Best lap time in the whole session (all parts), in seconds. */
  sessionBest: number | null, knockedOut: boolean, phase: QualiPhase,
  /** This lap directly follows a warm-up lap. */
  afterOutLap: boolean,
  /** Sectors 1 and 2 of the lap in progress, as soon as they are completed. */
  sectors: [number | null, number | null],
  /** Best time per sector in this session. */
  bestSectors: [number | null, number | null, number | null],
  /** Expected seconds for the sectors still to come on a flying lap (`lap_estimate`). */
  rest: number | null,
  /**
   * How many milliseconds the lap in progress has been running, counted from the moment
   * that we saw the car cross the finish line (an approximation).
   */
  lapMs: number | null,
  /** The mini sectors of the lap in progress; empty when there is none. */
  minis: [Array<Mini>, Array<Mini>, Array<Mini>],
  /** Best time per sector before the lap in progress: `best_sectors` counts this lap already. */
  toBeat: [number | null, number | null, number | null],
  /**
   * Seconds against `to_beat` within the sector he is in now, estimated from the positions
   * (`lap_delta`); negative = faster.
   */
  running: number | null,
  /** The lap completed in the last few seconds. */
  finished: FinishedLap | null,
};

/** What a car is doing now. */
export type QualiPhase = "pit" | "outLap" | "lap" | "stopped" | "unknown";

/** Result of registering one shortcut, for the settings. */
export type Registration = "ok" | "off" | "invalid" | "duplicate" | "taken";

export type ReportData = {
  /** "26.1 (25B78)"; `null` if macOS does not say. */
  macOs: string | null,
  /** "aarch64" (Apple silicon) or "x86_64". */
  processor: string, logs: ReportLogs,
};

/** The logs as they are. A log that does not exist (yet) is empty. */
export type ReportLogs = { crash: string, jumps: string, laptimer: string, };

/** One lap of a long run. */
export type RunLap = {
  /** Lap number in the session. */
  lap: number, time: number,
  /** After fuel correction: as if the car were as heavy as on the first lap of the run. */
  corrected: number,
  /** Counts for average and wear. If not: yellow flag or far off the pace. */
  counted: boolean,
};

/** A driver who is doing a long run now (only in the current session). */
export type Running = {
  number: string, compound: string,
  /** Counting laps so far. */
  laps: number,
  /** Average so far, after fuel correction. */
  average: number,
};

/** Flag state of one track sector (marshal sector). */
export type SectorFlag = "yellow" | "doubleYellow" | "slippery";

/** Overview of all sectors, derived from the Race Control messages. */
export type SectorOverview = {
  /** Highest sector number that appeared in a message (even if it is clear again). */
  highest: number,
  /** Sectors with a flag, sorted by number in ascending order. */
  flagged: Array<FlaggedSector>,
  /**
   * Number of marshal sectors of the circuit, from MultiViewer's circuit data. `null` as
   * long as that has not arrived yet.
   */
  total: number | null,
};

/** A completed sector: time, tyre and whether there was anything unusual in it. */
export type SectorRun = {
  /** The lap the sector was in (1 = first lap). */
  lap: number,
  /** 0, 1 or 2 (S1, S2, S3). */
  sector: number, time: number, compound: string,
  /** In or out of the pit lane during this sector (pit exit falls in S1, pit entry in S3). */
  pit: boolean,
  /** Safety Car, VSC or red flag during this sector, or not seen completely. */
  neutral: boolean,
};

/** Kind of session in the weekend. */
export type SessionKind = "practice" | "qualifying" | "sprint" | "race";

/** What we know about a session. */
export type SessionState = "waiting" | "live" | "archive" | "missing";

/** What the windows receive. */
export type SessionSummary = {
  key: number, name: string, kind: SessionKind, state: SessionState,
  /** For `Waiting`: from when the archive is expected to have it (ms, UTC). */
  readyMs: number | null, runs: number,
};

/**
 * Which kind of session MultiViewer shows, and exactly which session (`id`), so that
 * the settings window opens a profile once per session and not at every measurement.
 */
export type SessionType = { kind: SetupKind, id: string, };

/** The kinds of session for which a setup can open by itself. */
export type SetupKind = "practice" | "qualifying" | "race";

/** What the settings window shows of a setup. */
export type SetupSummary = {
  name: string, session: SetupKind | null,
  /** The windows, in the fixed order. */
  windows: Array<string>,
  /** The feeds and drivers of MultiViewer's video windows. */
  players: Array<string>,
  /** Saved with the same screens as now. */
  screensMatch: boolean,
};

/** Last known state, so that a new window can show something immediately. */
export type Shared = {
  connection: ConnectionState | null, snapshot: Snapshot | null, sectors: SectorOverview | null, crashes: Array<CrashAlert>,
  /** Remaining session time in seconds. */
  remaining: number | null,
  /**
   * F1 key of the circuit of the last session seen (for the rain radar). Stays when the
   * session stops: the weather is still there then.
   */
  circuit: number | null,
  /** Shape of the circuit of this session (sector window); `null` if it is unknown. */
  trackShape: TrackShape | null,
  /** Where the cars are; only as long as the sector window asks for it (`positions`). */
  positions: CarPositions | null, field: Field | null, moments: Array<Moment>,
  /** During qualifying, and in practice for the Potential window (`practice`). */
  quali: Quali | null, pits: PitBoard | null,
  /** Tyre wear per driver (window "Tyre wear" and "My driver"). */
  tyres: TyreBoard | null,
  /**
   * Long runs from practice and sets of tyres of the weekend (window "Long runs" and "My
   * driver").
   */
  weekend: WeekendBoard | null,
  /**
   * Kind of session (for opening a setup automatically). Stays when the session stops, so
   * that the setup does not open again for the same session.
   */
  sessionType: SessionType | null,
  /** Parts that MultiViewer does not deliver as expected (any more); see `contract`. */
  dataIssues: Array<DataIssue>,
  /** Racing number of the driver you clicked (`clicked`), until the next session. */
  clicked: string | null,
};

/** What a shortcut does. The names are the keys in the settings. */
export type ShortcutAction = "pauseAll" | "skipRedFlag" | "sessionStart" | "back" | "forward" | "return" | "toggleOverlays" | "away";

/** How an action went (event `shortcut`). */
export type ShortcutNews = { action: ShortcutAction, } & ({ "state": "running" } | { "state": "done", detail: string | null, } | { "state": "failed", error: string, });

/** What is on: a situation, or the default ("base"). */
export type Showing = "base" | Situation;

/** What you can set the light for. The same names as `SITUATIONS` in `src/lib/lights.ts`. */
export type Situation = "yellow" | "safetyCar" | "virtualSafetyCar" | "virtualSafetyCarEnding" | "red" | "green" | "chequered" | "crash";

/** What the window needs to show the track information. */
export type Snapshot = {
  track: TrackState, trackMessage: string, session: string,
  /**
   * Safety Car, and Race Control reported "SAFETY CAR IN THIS LAP": it comes in this lap.
   * F1's track status then still stays "4"; only the message says so.
   */
  safetyCarEnding: boolean,
};

export type Stage = "inLane" | "outLap" | "done";

export type SyncState = "offline" | "noPlayers" | "paused" | "ready" | "failed";

export type SyncStatus = {
  enabled: boolean, lead: string,
  /** The screen now being followed: the chosen leader, or a substitute if it is not open. */
  following: string | null, state: SyncState,
  /** Titles of the open screens (for choosing another leader). */
  titles: Array<string>,
  /** Number of other screens following the leader. */
  followers: number,
  /** Moment (ms since 1970) of the last successful sync. */
  lastSync: number | null,
  /** The leading player is showing live pictures: rewinding is not possible. */
  live: boolean,
  /** There is a point to return to. */
  canReturn: boolean,
};

/** The circuit as the sector window draws it. */
export type TrackShape = {
  /** F1 key of the circuit. */
  key: number,
  /** One lap, in driving direction; the last point connects to the first. */
  points: Array<[number, number]>,
  /**
   * Where each marshal sector begins: the first is sector 1, and so on. Empty if race
   * control's numbers do not belong to this circuit data.
   */
  sectors: Array<[number, number]>,
  /**
   * The circuit is this many degrees anticlockwise on the official map. Unrotated, north is
   * up (compared with real map coordinates for ten circuits on 22 Dec 2026).
   */
  rotation: number,
};

/** Track status as F1 sends it (codes 1, 2, 4, 5, 6, 7). */
export type TrackState = "allClear" | "yellow" | "safetyCar" | "red" | "virtualSafetyCar" | "virtualSafetyCarEnding" | "unknown";

export type TyreBoard = {
  lap: number | null, totalLaps: number | null,
  /** Race (not a sprint): then the rule of two compounds applies. */
  rule: boolean, fuelPerLap: number, rows: Array<TyreRow>,
};

export type TyreRow = {
  number: string, tla: string, name: string, colour: string, position: number, compound: string, new: boolean | null,
  /** Age of the set (including laps from earlier sessions). */
  age: number | null,
  /** Seconds per lap slower, after fuel correction. */
  loss: number | null,
  /** Clean laps that `loss` is based on. */
  cleanLaps: number, trend: TyreTrend,
  /** For `Rising` and `Cliff`: seconds per lap in the last laps. */
  trendRate: number | null, points: Array<WearPoint>,
  /** Only in a race (not a sprint). */
  rule: TyreRule | null,
};

/** The rule of two dry compounds in the race. */
export type TyreRule = "done" | "needed" | "wet";

export type TyreTrend = "collecting" | "steady" | "rising" | "cliff";

/**
 * One lap in the small chart: this many seconds slower than the fastest clean lap of the
 * stint, after fuel correction.
 */
export type WearPoint = {
  lap: number, delta: number,
  /** In dirty air (does not count if there are enough other laps). */
  traffic: boolean,
  /** Belongs to the cliff. */
  cliff: boolean,
};

export type WeekendBoard = {
  /** The session that is running in MultiViewer now. */
  current: number | null, currentKind: SessionKind | null, fuelPerLap: number, sessions: Array<SessionSummary>, drivers: Array<DriverWeekend>, running: Array<Running>,
};
