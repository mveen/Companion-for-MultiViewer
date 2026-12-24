// The logs in a problem report. The report becomes public, so this works with a list of
// what may stay, not of what must go: each word of a log line is kept only when it is a
// word Companion itself writes there, or a number or time. All else becomes "…".
// Pure functions; the report itself is made in problemReport.ts.

export const LEFT_OUT = "…";

/** What stays of each log at most, so that the whole report is about 30 kB. */
export const LOG_LIMITS = {
  crash: { lines: 90, chars: 10_000 },
  jumps: { lines: 150, chars: 12_000 },
  laptimer: { lines: 40, chars: 4_000 },
} as const;
const CRASHES_MAX = 2;
const FRAMES_MAX = 35;

const words = (text: string) => new Set(text.split(/\s+/).filter(Boolean));

/** Screens of F1 TV. A screen with any other title is left out. */
export const SCREEN_TITLES: readonly string[] = ["F1 LIVE", "INTERNATIONAL", "TRACKER", "DRIVER TRACKER", "DATA", "DATA CHANNEL", "PIT LANE"];

/** Every word the sync writes in jumps.log (reportLogs.test.ts compares them), and its error codes. */
const JUMP_WORDS = words(`
  UTC computer ERROR FAILED I MultiViewer NOT OpenF1 after answered anyway asked at available back be before by clock
  could data did does done else ends expected failed far first flag follow follows for found from hand has here in it
  jump landing lap last leader learn learned lines live loaded messages moved no not now of offset one outside pause
  paused planned probe red request result resumed s screens scrubbing search seek seen sent session skip so something
  stable start status step stopped sync syncing target the then timing to track try unchecked video was where yet you
  Started Aborted Inactive Finished Finalised Ends HTTP GraphQL
  noPlayers noClock noReturn noRedFlag noSession notStartedYet notFound timingDidNotFollow busy cancelled
`);
/** Every word quali.rs writes in laptimer.log, and the names of the sessions. */
const LAPTIMER_WORDS = words(`
  UTC computer lap S1 S1+S2 official timer diff Practice Qualifying Sprint Shootout Race Day
`);
/** What Rust itself says in a panic, without the values in it. */
const PANIC_WORDS = words(`
  index out of bounds the len is but called on a an value \`Option::unwrap()\` \`Result::unwrap()\` \`None\` \`Err\`
  attempt to add subtract multiply divide by zero negate with overflow calculate remainder divisor
  range start end slice length for starts ends at byte not char boundary inside
  already borrowed mutably BorrowMutError BorrowError RefCell explicit panic internal error entered unreachable code
  assertion failed no message capacity poisoned there reactor running must be called from context runtime
`);
const CRASH_WORDS = words("UTC computer Companion crashed thread main unnamed tokio-rt-worker tokio-runtime-worker");

/** Numbers, dates, clock times, a racing number, a part of qualifying, and the signs between them. */
const PLAIN = [
  /^[+-]?\d{1,7}(\.\d{1,3})?$/,
  /^\d{4}-\d{2}-\d{2}$/,
  /^\d{1,2}:\d{2}:\d{2}(\.\d)?$/,
  /^#\d{1,3}$/,
  /^Q[1-3?]$/,
  /^(\?|-|---|===|->|=)$/,
];

/** Keeps the known words of a line, and its indent. */
export function onlyKnown(line: string, known: ReadonlySet<string>): string {
  // Titles and messages stand between quotes; they count as one word.
  const parts = [...line.matchAll(/"[^"]*"|\S+/g)].map(([part]) => {
    if (part.startsWith('"')) return SCREEN_TITLES.includes(part.slice(1, -1)) ? part : LEFT_OUT;
    const [, open, core, close] = /^(\(?)(.*?)([),;:.]*)$/.exec(part)!;
    return !core || known.has(core) || PLAIN.some((p) => p.test(core)) ? part : `${open}${LEFT_OUT}${close}`;
  });
  const text = parts
    .filter((part, i) => part !== LEFT_OUT || parts[i - 1] !== LEFT_OUT)
    .join(" ")
    .replace(/ (?=[),;:])/g, "");
  return text ? " ".repeat(Math.min(8, line.length - line.trimStart().length)) + text : "";
}

/** Where in the code: only a file of Companion, of a package or of Rust, never where it was on disk. */
export function codePlace(place: string): string {
  const own = /^src\/[\w/]+\.rs:\d+(:\d+)?$/.exec(place)?.[0];
  const elsewhere = /^\/.*\/registry\/src\/[^/]+\/([\w.+-]+\/[\w./-]+\.rs:\d+(?::\d+)?)$/.exec(place)?.[1];
  const rust = /^\/rustc\/[0-9a-f]+\/([\w./-]+\.rs:\d+(?::\d+)?)$/.exec(place)?.[1];
  return own ?? elsewhere ?? rust ?? LEFT_OUT;
}

/** One line of a backtrace: its number and the name of the function; null when it is something else. */
function frame(line: string): string | null {
  const [, number, raw] = /^\s*(\d{1,3}):\s+(.+)$/.exec(line) ?? [];
  if (!raw) return null;
  const name = raw.replace(/::h[0-9a-f]{16}$/, "");
  const isCode = /^[\w$]+$/.test(name) || (name.includes("::") && /^[\w$:<>{}&*,()[\] =;#'.+-]+$/.test(name));
  return `    ${number}: ${isCode ? name.slice(0, 120) : LEFT_OUT}`;
}

/** The last crashes in crash.log (panic_log.rs), each with the top of its backtrace. */
export function crashLines(log: string): string[] {
  const crashes: string[][] = [];
  let part: "head" | "why" | "backtrace" = "head";
  let frames = 0;
  for (const line of log.split("\n")) {
    if (/^=== .* Companion crashed$/.test(line)) {
      crashes.push([onlyKnown(line, CRASH_WORDS)]);
      part = "head";
      frames = 0;
      continue;
    }
    // The log is read from halfway: what comes before the first whole crash is not used.
    const crash = crashes.at(-1);
    if (!crash) continue;
    if (line === "  backtrace:") {
      part = "backtrace";
      crash.push(line);
    } else if (part === "backtrace") {
      // The lines in between say where a file was on the disk of whoever built it.
      const text = frame(line);
      if (text && frames++ < FRAMES_MAX) crash.push(text);
    } else if (part === "head" && line.startsWith("  where: ")) crash.push(`  where: ${codePlace(line.slice(9))}`);
    else if (part === "head" && line.startsWith("  why: ")) {
      part = "why";
      crash.push(`  why: ${onlyKnown(line.slice(7), PANIC_WORDS)}`);
    } else if (part === "head") crash.push(onlyKnown(line, CRASH_WORDS));
    // A message of more lines: the first one says enough.
  }
  return crashes.slice(-CRASHES_MAX).flat();
}

const plainLines = (log: string, known: ReadonlySet<string>) =>
  log
    .split("\n")
    .map((line) => onlyKnown(line, known))
    .filter((line) => line !== "");

export const jumpLines = (log: string): string[] => plainLines(log, JUMP_WORDS);
export const laptimerLines = (log: string): string[] => plainLines(log, LAPTIMER_WORDS);

/** The last lines that fit. */
export function lastLines(lines: readonly string[], limit: { lines: number; chars: number }): string[] {
  const out: string[] = [];
  let left = limit.chars;
  for (const line of lines.slice(-limit.lines).reverse()) {
    left -= line.length + 1;
    if (left < 0) break;
    out.unshift(line);
  }
  return out;
}
