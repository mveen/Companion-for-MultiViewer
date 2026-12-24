// Icon and colour per kind of race control message. Own drawings (24x24).
// The kinds must match `MessageKind` in src-tauri/src/model/kinds.rs (checked by rcmIcons.test.ts).

export const MESSAGE_KINDS = [
  "flagBlackOrange",
  "flagBlackWhite",
  "standingStart",
  "rollingStart",
  "extraFormationLap",
  "incidentNoted",
  "incidentUnderInvestigation",
  "incidentNoFurtherInvestigation",
  "incidentNoFurtherAction",
  "incidentInvestigationAfterSession",
  "lapTimeDeleted",
  "offTrack",
  "spun",
  "missedApex",
  "carStopped",
  "gripLow",
  "gripSlippery",
  "gripNormal",
  "timePenalty",
  "penaltyServed",
  "stopGoPenalty",
  "driveThroughPenalty",
  "trackTestCompleted",
  "sessionResume",
  "sessionStartDelayed",
  "sessionDurationChanged",
  "correction",
  "weather",
  "pitEntryOpen",
  "pitEntryClosed",
  "pitExitOpen",
  "pitExitClosed",
  "safetyCarPitLane",
  "safetyCarStartFinish",
  "drsEnabled",
  "drsDisabled",
  "overtakeEnabled",
  "overtakeDisabled",
  "lappedCarsMayOvertake",
  "lappedCarsMayNotOvertake",
  "marshalsOnTrack",
  "other",
] as const;
export type MessageKind = (typeof MESSAGE_KINDS)[number];

export type IconId =
  | "flagBlackWhite"
  | "flagBlackOrange"
  | "startLights"
  | "formationLap"
  | "incident"
  | "investigation"
  | "checkCircle"
  | "clockX"
  | "clockPlus"
  | "clockCheck"
  | "stopGo"
  | "driveThrough"
  | "car"
  | "drop"
  | "play"
  | "clock"
  | "info"
  | "weather"
  | "badgeIn"
  | "badgeOut"
  | "badgeSc"
  | "badgeDrs"
  | "badgeOt"
  | "overtake";
export type IconTone = "red" | "orange" | "green" | "white";

export const TONE_COLOUR: Record<IconTone, string> = {
  red: "var(--flag-red)",
  orange: "var(--flag-yellow)",
  green: "var(--flag-green)",
  white: "var(--text)",
};

/** The square on the right of a message bar: F1 TV colour per tone, with its ink. */
export const TILE_COLOUR: Record<IconTone, { background: string; ink: string }> = {
  red: { background: "var(--flag-red)", ink: "var(--text)" },
  orange: { background: "var(--flag-yellow)", ink: "var(--ink)" },
  green: { background: "var(--flag-green)", ink: "var(--ink)" },
  white: { background: "#e8e8f0", ink: "var(--ink)" },
};

// Cut-outs take the tile colour, so they stay visible when the shape itself is dark.
const DARK = "var(--knockout, #111)";
const badge = (label: string, size: number) =>
  `<rect x="1" y="5" width="22" height="14" rx="3.5" fill="currentColor"/>` +
  `<text x="12" y="15.4" font-size="${size}" font-weight="800" text-anchor="middle" style="fill:${DARK}" font-family="-apple-system,Helvetica,Arial,sans-serif">${label}</text>`;
const stroke = `fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"`;
const flagPole = `<path d="M4.5 3v19" stroke="#fff" stroke-width="2" stroke-linecap="round"/>`;

export const ICON_SVG: Record<IconId, string> = {
  startLights:
    `<rect x="6.5" y="1" width="11" height="22" rx="4" fill="none" stroke="currentColor" stroke-width="2"/>` +
    [6, 12, 18].map((y) => `<circle cx="12" cy="${y}" r="2.4" fill="currentColor"/>`).join(""),
  formationLap: `<path d="M19.5 12a7.5 7.5 0 1 1-2.6-5.7" ${stroke} stroke-width="2.6"/><path d="M17.6 1.8v5h-5" ${stroke} stroke-width="2.6"/>`,
  incident:
    `<circle cx="12" cy="12" r="10.5" fill="currentColor"/>` +
    `<rect x="10.8" y="5.5" width="2.4" height="8" rx="1.2" style="fill:${DARK}"/><circle cx="12" cy="17.6" r="1.5" style="fill:${DARK}"/>`,
  investigation:
    `<circle cx="10" cy="10" r="7.5" ${stroke} stroke-width="2.6"/><path d="M15.6 15.6L21.5 21.5" ${stroke} stroke-width="3"/>` +
    `<path d="M10 6.4v4.2" ${stroke} stroke-width="2.2"/><circle cx="10" cy="13.4" r="1.2" fill="currentColor"/>`,
  checkCircle: `<circle cx="12" cy="12" r="10" ${stroke}/><path d="M7.2 12.4l3.2 3.2 6.4-7" ${stroke}/>`,
  clockX:
    `<circle cx="14" cy="13.5" r="8.5" ${stroke}/><path d="M14 8.8v5l3.2 2" ${stroke}/>` +
    `<circle cx="7" cy="7" r="6" fill="currentColor"/><path d="M4.6 4.6l4.8 4.8M9.4 4.6l-4.8 4.8" style="stroke:${DARK}" stroke-width="2" stroke-linecap="round"/>`,
  clockPlus:
    `<circle cx="11" cy="13" r="8.5" ${stroke}/><path d="M11 8.4v4.8l3.2 2" ${stroke}/>` +
    `<circle cx="18" cy="6" r="5.5" fill="currentColor"/><path d="M18 3.2v5.6M15.2 6h5.6" style="stroke:${DARK}" stroke-width="2" stroke-linecap="round"/>`,
  clockCheck:
    `<circle cx="11" cy="13" r="8.5" ${stroke}/><path d="M11 8.4v4.8l3.2 2" ${stroke}/>` +
    `<circle cx="18" cy="6" r="5.5" fill="currentColor"/><path d="M15.4 6.2l1.9 1.9 3.3-3.8" fill="none" style="stroke:${DARK}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>`,
  stopGo:
    `<polygon points="8,1.5 16,1.5 22.5,8 22.5,16 16,22.5 8,22.5 1.5,16 1.5,8" fill="currentColor"/>` +
    `<rect x="6.5" y="10.4" width="11" height="3.2" rx="1" style="fill:${DARK}"/>`,
  driveThrough:
    `<rect x="2" y="4.5" width="20" height="15" rx="3.5" ${stroke}/><path d="M6 12h10.5M12.8 8l4 4-4 4" ${stroke}/>`,
  car:
    `<path d="M2.5 15.5l1.8-5.2a2.4 2.4 0 0 1 2.3-1.6h10.8a2.4 2.4 0 0 1 2.3 1.6l1.8 5.2v3.2H2.5z" ${stroke} stroke-width="2"/>` +
    `<circle cx="7" cy="18.7" r="2.1" fill="currentColor"/><circle cx="17" cy="18.7" r="2.1" fill="currentColor"/>`,
  drop: `<path d="M12 2.5C12 2.5 5 10.2 5 15a7 7 0 0 0 14 0c0-4.8-7-12.5-7-12.5z" fill="currentColor"/>`,
  play: `<circle cx="12" cy="12" r="10" ${stroke}/><polygon points="9.5,7.5 17,12 9.5,16.5" fill="currentColor"/>`,
  clock: `<circle cx="12" cy="12" r="10" ${stroke}/><path d="M12 6.5V12l3.8 2.4" ${stroke}/>`,
  info:
    `<circle cx="12" cy="12" r="10" ${stroke}/><circle cx="12" cy="7.6" r="1.4" fill="currentColor"/><path d="M12 10.8v6.2" ${stroke}/>`,
  weather: `<path d="M7 18.5a4.6 4.6 0 0 1-.5-9.2A6.2 6.2 0 0 1 18.4 10a4.3 4.3 0 0 1-.6 8.5z" ${stroke}/>`,
  badgeIn: badge("IN", 9),
  badgeOut: badge("OUT", 8),
  badgeSc: badge("SC", 9),
  badgeDrs: badge("DRS", 8),
  badgeOt: badge("OT", 9),
  overtake: `<path d="M3.5 8h14M13.5 4l4 4-4 4M20.5 16h-14M10.5 12l-4 4 4 4" ${stroke}/>`,
  flagBlackWhite:
    flagPole +
    `<polygon points="5.5,4 21,4 5.5,15.5" fill="#fff"/><polygon points="21,4 21,15.5 5.5,15.5" fill="#111"/>` +
    `<rect x="5.5" y="4" width="15.5" height="11.5" fill="none" stroke="#fff" stroke-width="1.4"/>`,
  flagBlackOrange:
    flagPole +
    `<rect x="5.5" y="4" width="15.5" height="11.5" fill="#111" stroke="#fff" stroke-width="1.4"/><circle cx="13.2" cy="9.8" r="3.6" fill="#ff8a00"/>`,
};

export const ICON_FOR: Record<MessageKind, { icon: IconId; tone: IconTone }> = {
  flagBlackOrange: { icon: "flagBlackOrange", tone: "white" },
  flagBlackWhite: { icon: "flagBlackWhite", tone: "white" },
  standingStart: { icon: "startLights", tone: "red" },
  rollingStart: { icon: "startLights", tone: "orange" },
  extraFormationLap: { icon: "formationLap", tone: "orange" },
  incidentNoted: { icon: "incident", tone: "orange" },
  incidentUnderInvestigation: { icon: "investigation", tone: "red" },
  incidentNoFurtherInvestigation: { icon: "checkCircle", tone: "green" },
  incidentNoFurtherAction: { icon: "checkCircle", tone: "green" },
  incidentInvestigationAfterSession: { icon: "investigation", tone: "orange" },
  lapTimeDeleted: { icon: "clockX", tone: "red" },
  offTrack: { icon: "car", tone: "orange" },
  spun: { icon: "car", tone: "orange" },
  missedApex: { icon: "car", tone: "orange" },
  carStopped: { icon: "car", tone: "red" },
  gripLow: { icon: "drop", tone: "orange" },
  gripSlippery: { icon: "drop", tone: "orange" },
  gripNormal: { icon: "drop", tone: "green" },
  timePenalty: { icon: "clockPlus", tone: "red" },
  penaltyServed: { icon: "clockCheck", tone: "green" },
  stopGoPenalty: { icon: "stopGo", tone: "red" },
  driveThroughPenalty: { icon: "driveThrough", tone: "red" },
  trackTestCompleted: { icon: "info", tone: "white" },
  sessionResume: { icon: "play", tone: "green" },
  sessionStartDelayed: { icon: "clock", tone: "orange" },
  sessionDurationChanged: { icon: "clock", tone: "orange" },
  correction: { icon: "info", tone: "white" },
  weather: { icon: "weather", tone: "white" },
  pitEntryOpen: { icon: "badgeIn", tone: "green" },
  pitEntryClosed: { icon: "badgeIn", tone: "red" },
  pitExitOpen: { icon: "badgeOut", tone: "green" },
  pitExitClosed: { icon: "badgeOut", tone: "red" },
  safetyCarPitLane: { icon: "badgeSc", tone: "orange" },
  safetyCarStartFinish: { icon: "badgeSc", tone: "orange" },
  drsEnabled: { icon: "badgeDrs", tone: "green" },
  drsDisabled: { icon: "badgeDrs", tone: "red" },
  overtakeEnabled: { icon: "badgeOt", tone: "green" },
  overtakeDisabled: { icon: "badgeOt", tone: "red" },
  lappedCarsMayOvertake: { icon: "overtake", tone: "green" },
  lappedCarsMayNotOvertake: { icon: "overtake", tone: "red" },
  marshalsOnTrack: { icon: "incident", tone: "orange" },
  other: { icon: "info", tone: "white" },
};
