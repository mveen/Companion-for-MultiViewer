// The report a user can paste into a public issue. Because everyone can read it, it is
// built from a list of what may be in it: each line below reads one known part and turns it
// into a number, a yes or no, or a word from a fixed list. So a new setting or field never
// ends up in it by itself; the type of SETTINGS asks for a decision about each one.
// Pure functions; ProblemReport.svelte shows and copies the text. The report is in English,
// whatever the language of the app, for whoever reads the issue.
import { DRIVER_VIEWS } from "./driverLine";
import type { BuildInfo } from "./buildInfo";
import { versionLabel } from "./buildInfo";
import { PROFILE_KINDS, readDataIssues, readSessionType, tileState } from "./configView";
import type { Triggers } from "./director";
import { errorKey, type LightsStatus } from "./lights";
import type { SyncStatus } from "./race";
import { crashLines, jumpLines, laptimerLines, lastLines, LEFT_OUT, LOG_LIMITS, SCREEN_TITLES } from "./reportLogs";
import { APPEARANCES, DEFAULT_SETTINGS, type Settings } from "./settings";
import { MAP_DRIVERS, SECTOR_VIEWS } from "./sectors";
import { WINDOW_LABELS } from "./windows";
import type { ReportData } from "./coreTypes";

export type { ReportData } from "./coreTypes";

export type ReportInput = {
  now: Date;
  build: BuildInfo;
  locale: string;
  /** null = the core could not be asked. */
  data: ReportData | null;
  connection: { kind: string; reason?: string } | null;
  sessionType: unknown;
  dataIssues: unknown;
  sync: SyncStatus | null;
  windows: { visible: Record<string, boolean>; placing: readonly string[]; onTop: Record<string, boolean> };
  /** Only how many there are: a name may be personal. */
  setups: number;
  phone: { enabled: boolean; error: string | null; phones: number } | null;
  lights: LightsStatus | null;
  settings: Settings;
};

const number = (value: unknown): string => (typeof value === "number" && Number.isFinite(value) ? String(value) : LEFT_OUT);
const onOff = (value: unknown): string => (value === true ? "on" : "off");
const oneOf =
  (known: readonly string[]) =>
  (value: unknown): string =>
    known.find((k) => k === value) ?? LEFT_OUT;
const howMany = (value: object): string => String(Object.keys(value).length);

/** The parts of a group that differ from the default, by the names of the default. */
function changed<T extends object>(value: T, usual: T, show: (value: unknown) => string): string {
  const names = (Object.keys(usual) as (keyof T & string)[]).filter((name) => value[name] !== usual[name]);
  return names.map((name) => `${name} ${show(value[name])}`).join(", ") || "as usual";
}

/** How each setting is shown. What the user typed or what comes from a device is only "chosen" or a count. */
const SETTINGS: { [K in keyof Settings]: (value: Settings[K]) => string } = {
  raceControlDisplaySeconds: number,
  raceControlShowLap: onOff,
  crashDisplaySeconds: number,
  radarCircuit: (v) => (v === "auto" ? v : number(v)),
  radarRangeKm: number,
  syncEnabled: onOff,
  syncLead: (v) => (SCREEN_TITLES.includes(v) ? v : "another screen"),
  jumpSeconds: number,
  drivers: (v) => `${v.filter(Boolean).length} chosen`,
  driverViews: (v) => v.map(oneOf(DRIVER_VIEWS)).join(", "),
  battle: (v) => changed(v, DEFAULT_SETTINGS.battle, number),
  qualiRows: number,
  qualiLapBars: onOff,
  pitLoss: number,
  pitDriver: (v) => (v ? "chosen" : "not chosen"),
  scLossShare: number,
  vscLossShare: number,
  pitLossOwn: (v) => `${howMany(v)} circuits`,
  textSize: number,
  textFollowsWindow: (v) => changed(v, DEFAULT_SETTINGS.textFollowsWindow, onOff),
  appearance: oneOf(APPEARANCES),
  autoProfile: onOff,
  startMultiViewer: onOff,
  openLiveSession: onOff,
  checkUpdates: onOff,
  directorTriggers: (v) => changed<Triggers>(v, DEFAULT_SETTINGS.directorTriggers, onOff),
  shortcuts: (v) => changed(v, DEFAULT_SETTINGS.shortcuts, (key) => (key ? "changed" : "off")),
  skipLeadIn: number,
  tyresShowRule: onOff,
  sectorsView: oneOf(SECTOR_VIEWS),
  sectorsDrivers: oneOf(MAP_DRIVERS),
  sectorsTurn: (v) => `${howMany(v)} circuits`,
  lights: (v) =>
    `${onOff(v.enabled)}, room ${v.group ? "chosen" : "not chosen"}, goes back to ${v.base ? oneOf(["scene", "colour", "off"])(v.base.kind) : "nothing chosen"}`,
};

/** The settings that differ from the default. */
export function settingLines(settings: Settings): string[] {
  return (Object.keys(SETTINGS) as (keyof Settings)[]).flatMap((name) => {
    const show = SETTINGS[name] as (value: unknown) => string;
    const value = show(settings[name]);
    return value === show(DEFAULT_SETTINGS[name]) ? [] : [`${name}: ${value}`];
  });
}

/** Why there is no connection, as far as it is a known kind: the text itself can hold an address. */
function reasonKind(reason: string): string {
  const status = /^HTTP (\d{3})\b/.exec(reason)?.[1];
  if (status) return ` (HTTP ${status})`;
  return reason.startsWith("GraphQL") ? " (question refused)" : "";
}

function multiViewerLines({ connection, sessionType, dataIssues, sync }: ReportInput): string[] {
  const kind = oneOf(["connected", "waitingForSession", "disconnected"])(connection?.kind);
  const session = oneOf(PROFILE_KINDS)(readSessionType(sessionType)?.kind);
  const state = oneOf(["offline", "noPlayers", "paused", "ready", "failed"])(sync?.state);
  return [
    `MultiViewer: ${connection ? kind + (kind === "disconnected" ? reasonKind(connection.reason ?? "") : "") : "not asked yet"} (Companion does not know its version)`,
    `Session: ${session === LEFT_OUT ? "none" : session}`,
    `Screens: ${sync ? `${number(sync.titles.length)}, ${sync.live ? "live" : "replay or none"}, sync ${sync.enabled ? state : "off"}` : "unknown"}`,
    `Data not as expected: ${readDataIssues(dataIssues).join(", ") || "none"}`,
  ];
}

function windowLine({ visible, placing, onTop }: ReportInput["windows"]): string {
  const extra = { shown: "", hidden: "", moving: " (being placed)", covered: " (not on top)" };
  const open = WINDOW_LABELS.filter((label) => visible[label]).map((label) => label + extra[tileState(label, visible, placing, onTop)]);
  return `Open windows: ${open.join(", ") || "none"}`;
}

/** A log with its heading; empty logs say so, because that is an answer too. */
const logPart = (name: string, lines: string[]) => ["", `--- ${name} ---`, ...(lines.length > 0 ? lines : ["(empty)"])];

/**
 * A second look at the finished text, in case something slipped through the lists above:
 * home folders, e-mail and network addresses, and long codes such as a key.
 */
export function scrub(text: string): string {
  return text
    .replace(/\/(Users|home)\/[^/\n]+/g, "~")
    .replace(/[\w.+-]+@[\w-]+(\.[\w-]+)+/g, LEFT_OUT)
    .replace(/(?<![\d.])\d{1,3}(\.\d{1,3}){3}(?![\d.])/g, LEFT_OUT)
    .replace(/(?<![\w:])(?:[0-9a-f]{0,4}:){2,}[0-9a-f]{0,4}(?![\w:])/gi, (found) => (/^\d{1,2}:\d{2}:\d{2}$/.test(found) || !/\d/.test(found) ? found : LEFT_OUT))
    .replace(/[\w+/=-]{32,}/g, (found) => (/\d/.test(found) && /[a-z]/i.test(found) ? LEFT_OUT : found));
}

export function problemReport(input: ReportInput): string {
  const { build, data, phone, lights, now } = input;
  const own = build.dirty || (build.branch !== null && build.branch !== "main");
  const settings = settingLines(input.settings);
  const macOs = /^\d+(\.\d+)*( \([0-9A-Za-z]+\))?$/.exec(data?.macOs ?? "")?.[0] ?? "unknown";
  const log = (name: keyof typeof LOG_LIMITS, read: (log: string) => string[]) =>
    logPart(`${name}.log`, data ? lastLines(read(data.logs[name]), LOG_LIMITS[name]) : ["(could not be read)"]);
  return scrub(
    [
      "Companion for MultiViewer: problem report",
      `Made: ${now.toISOString().slice(0, 16).replace("T", " ")} UTC`,
      `Companion: ${versionLabel(build)}${own ? ", own build" : ""}`,
      `macOS: ${macOs}, ${oneOf(["aarch64", "x86_64"])(data?.processor)}`,
      `Language: ${oneOf(["en", "nl", "de", "fr", "es"])(input.locale)}`,
      ...multiViewerLines(input),
      windowLine(input.windows),
      `Setups: ${number(input.setups)}`,
      `Phone: ${phone ? `${onOff(phone.enabled)}, ${number(phone.phones)} connected${phone.error ? `, error ${oneOf(["port"])(phone.error)}` : ""}` : "unknown"}`,
      `Hue Bridge: ${lights?.bridge ? "paired" : "not paired"}${lights?.error ? `, error ${errorKey(lights.error).split(".").at(-1)}` : ""}`,
      "",
      "--- settings that differ from the default ---",
      ...(settings.length > 0 ? settings : ["(none)"]),
      ...log("crash", crashLines),
      ...log("jumps", jumpLines),
      ...log("laptimer", laptimerLines),
    ].join("\n"),
  );
}
