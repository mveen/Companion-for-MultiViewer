// @ts-nocheck: a script for the terminal; the tests that use it do check it
// Compares the form of two recordings: which fields there are, of which type, and in what kind
// of notation ("+9.999", "9:99.999", empty). Not the values. To see whether MultiViewer changed
// something, or whether the made-up recordings of the tests still have the form of a real one.
//
// Usage:   node tools/compare-recordings.mjs <own recording>.jsonl.gz
//              src-tauri/tests/fixtures/made-up-race.jsonl.gz     (or -quali, -practice)
//
// Not every difference is a change: a race without a penalty has no message about one.
import fs from "node:fs";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

/** Texts of which the exact words matter (a status, a kind of message), not only the notation. */
const WORDS = /\.(Status|Started|Category|SubCategory|Flag|Scope|Compound|New|Type|SessionType)$/;
/** Free texts: only that there is one. */
const FREE = /\.(Message|Name|OfficialName|BroadcastName|FullName|FirstName|LastName|Tla|Reference|TeamName|TeamColour|HeadshotUrl|PublicIdRight|Location|ShortName|Code|Path)$/;

const isNumberKeys = (object) => {
  const keys = Object.keys(object);
  return keys.length > 0 && keys.every((k) => /^\d+$/.test(k));
};

/** A text with every digit as 9, so that only the notation is left. */
function notation(path, value) {
  if (value === "") return "empty text";
  if (WORDS.test(path)) return `text ${JSON.stringify(value)}`;
  if (FREE.test(path)) return "text";
  return `text like ${JSON.stringify(value.replace(/\d/g, "9"))}`;
}

/** Everything that says something about the form: a set of lines "path: kind". */
export function form(states) {
  const found = new Set();
  const walk = (value, path) => {
    if (Array.isArray(value)) {
      found.add(`${path}: list`);
      value.forEach((v) => walk(v, `${path}[]`));
    } else if (value !== null && typeof value === "object") {
      const numbered = isNumberKeys(value) && !path.endsWith("Channels");
      found.add(numbered ? `${path}: object by number` : `${path}: object with ${Object.keys(value).sort().join(", ") || "nothing"}`);
      for (const [key, v] of Object.entries(value)) walk(v, numbered ? `${path}.#` : `${path}.${key}`);
    } else if (typeof value === "string") found.add(`${path}: ${notation(path, value)}`);
    else found.add(`${path}: ${value === null ? "null" : typeof value === "number" && !Number.isInteger(value) ? "fraction" : typeof value}`);
  };
  states.forEach((state) => walk(state, ""));
  return found;
}

/** The measurements in the text of a recording. */
export function states(text) {
  return text.split("\n").filter((l) => l.trim()).map((l) => JSON.parse(l).state).filter(Boolean);
}

/** What only one of the two has. */
export function differences(a, b) {
  const [formA, formB] = [form(a), form(b)];
  return {
    onlyFirst: [...formA].filter((l) => !formB.has(l)).sort((x, y) => x.localeCompare(y)),
    onlySecond: [...formB].filter((l) => !formA.has(l)).sort((x, y) => x.localeCompare(y)),
  };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const files = process.argv.slice(2);
  if (files.length !== 2) {
    console.error("Usage: node tools/compare-recordings.mjs <recording>.jsonl.gz <other recording>.jsonl.gz");
    process.exit(1);
  }
  const read = (file) => states(zlib.gunzipSync(fs.readFileSync(file)).toString("utf8"));
  const { onlyFirst, onlySecond } = differences(read(files[0]), read(files[1]));
  for (const [file, lines] of [[files[0], onlyFirst], [files[1], onlySecond]]) {
    console.log(`Only in ${file}: ${lines.length || "nothing"}`);
    lines.forEach((l) => console.log(`  ${l}`));
  }
}
