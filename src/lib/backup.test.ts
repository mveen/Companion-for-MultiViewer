import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { STORED } from "./about";
import {
  BACKUP_APP,
  BACKUP_FILES,
  BACKUP_KEYS,
  NOT_BACKED_UP,
  backupFileName,
  backupText,
  makeBackup,
  parseBackup,
  restoreStorage,
  type KeyValueStore,
} from "./backup";

class MemoryStore implements KeyValueStore {
  data = new Map<string, string>();
  constructor(init: Record<string, string> = {}) {
    for (const [k, v] of Object.entries(init)) this.data.set(k, v);
  }
  getItem(key: string) {
    return this.data.get(key) ?? null;
  }
  setItem(key: string, value: string) {
    this.data.set(key, value);
  }
  removeItem(key: string) {
    this.data.delete(key);
  }
}

const NOW = new Date("2026-12-14T15:30:00Z");
const FILES = {
  "window-positions.json": '{"crash":{"x":1,"y":2,"w":300,"h":200},"radar":{"x":5,"y":6,"w":400,"h":300}}',
  "window-setups.json": '[{"name":"Laptop + beamer"},{"name":"Laptop"}]',
  "zoom.json": '{"config":1.1}',
};

describe("making a backup", () => {
  it("takes the known storage keys and files, and nothing else", () => {
    const store = new MemoryStore({
      "companion.settings": '{"syncEnabled":true}',
      "companion.locale": "nl",
      "companion.setupSession": "race-123",
      "something.else": "x",
    });
    const backup = makeBackup(store, { ...FILES, "crash.log": "boom" }, NOW, "0.1.0 (build 180)");
    expect(backup.app).toBe(BACKUP_APP);
    expect(backup.exported).toBe("2026-12-14T15:30:00.000Z");
    expect(backup.storage).toEqual({ "companion.settings": '{"syncEnabled":true}', "companion.locale": "nl" });
    expect(Object.keys(backup.files).sort()).toEqual(Object.keys(FILES).sort());
  });

  it("reads back exactly what it wrote", () => {
    const store = new MemoryStore({ "companion.settings": "{}", "companion.pitsTab": "stops" });
    const backup = makeBackup(store, FILES, NOW, "v");
    const parsed = parseBackup(backupText(backup));
    expect(parsed.ok).toBe(true);
    if (!parsed.ok) return;
    expect(parsed.backup).toEqual(backup);
    expect(parsed.summary).toEqual({ exported: NOW, version: "v", setups: 2, windows: 2 });
  });

  it("suggests a file name with the date", () => {
    expect(backupFileName(new Date(2026, 0, 5, 23, 59))).toBe("Companion settings 2026-01-05.json");
  });
});

describe("reading a backup", () => {
  const good = () => JSON.parse(backupText(makeBackup(new MemoryStore({ "companion.settings": "{}" }), FILES, NOW, "v")));

  it("refuses files that are not a Companion backup", () => {
    for (const text of ["", "not json", "[]", "{}", '{"app":"other","format":1}', JSON.stringify({ ...good(), format: "1" })]) {
      expect(parseBackup(text)).toEqual({ ok: false, reason: "notBackup" });
    }
  });

  it("refuses a backup from a newer version", () => {
    expect(parseBackup(JSON.stringify({ ...good(), format: 99 }))).toEqual({ ok: false, reason: "newer" });
  });

  it("refuses the whole file if one part is damaged", () => {
    const brokenFile = good();
    brokenFile.files["zoom.json"] = "{oops";
    expect(parseBackup(JSON.stringify(brokenFile))).toEqual({ ok: false, reason: "damaged" });
    const brokenSettings = good();
    brokenSettings.storage["companion.settings"] = "{oops";
    expect(parseBackup(JSON.stringify(brokenSettings))).toEqual({ ok: false, reason: "damaged" });
    const notText = good();
    notText.storage["companion.locale"] = 3;
    expect(parseBackup(JSON.stringify(notText))).toEqual({ ok: false, reason: "damaged" });
    expect(parseBackup(JSON.stringify({ ...good(), files: [] }))).toEqual({ ok: false, reason: "damaged" });
  });

  it("drops keys and files it does not know, so nothing else can be written", () => {
    const raw = good();
    raw.storage["evil.key"] = "x";
    raw.files["../../evil.json"] = "{}";
    raw.files["crash.log"] = "{}";
    const parsed = parseBackup(JSON.stringify(raw));
    expect(parsed.ok).toBe(true);
    if (!parsed.ok) return;
    expect(Object.keys(parsed.backup.storage)).toEqual(["companion.settings"]);
    expect(Object.keys(parsed.backup.files).sort()).toEqual(Object.keys(FILES).sort());
  });

  it("copes without a date or version", () => {
    const raw = good();
    delete raw.exported;
    delete raw.version;
    const parsed = parseBackup(JSON.stringify(raw));
    expect(parsed.ok && parsed.summary.exported).toBe(null);
  });
});

describe("restoring web storage", () => {
  it("sets what is in the backup and removes the rest of its keys", () => {
    const store = new MemoryStore({ "companion.locale": "en", "companion.pitsTab": "tyres", "companion.setupSession": "s", other: "o" });
    const parsed = parseBackup(backupText(makeBackup(new MemoryStore({ "companion.locale": "nl" }), {}, NOW, "v")));
    if (!parsed.ok) throw new Error("expected a valid backup");
    restoreStorage(parsed.backup, store);
    expect(Object.fromEntries(store.data)).toEqual({ "companion.locale": "nl", "companion.setupSession": "s", other: "o" });
  });

  const before = { "companion.settings": '{"textSize":15}', "companion.pitsTab": "tyres", other: "o" };
  const after = () => makeBackup(new MemoryStore({ "companion.settings": '{"textSize":20}', "companion.locale": "nl" }), {}, NOW, "v");

  it("can be undone, for when the settings files cannot be replaced", () => {
    const store = new MemoryStore(before);
    const undo = restoreStorage(after(), store);
    expect(store.getItem("companion.locale")).toBe("nl");
    undo();
    expect(Object.fromEntries(store.data)).toEqual(before);
  });

  it("changes nothing when one value does not fit", () => {
    class FullStore extends MemoryStore {
      setItem(key: string, value: string) {
        if (key === "companion.locale") throw new Error("QuotaExceededError");
        super.setItem(key, value);
      }
    }
    const store = new FullStore(before);
    expect(() => restoreStorage(after(), store)).toThrow("QuotaExceededError");
    expect(Object.fromEntries(store.data)).toEqual(before);
  });
});

describe("the backup covers everything that is stored", () => {
  it("decides for every web storage key whether it goes in", () => {
    const listed = STORED.filter((s) => s.place === "webkit").map((s) => s.name);
    expect([...BACKUP_KEYS, ...NOT_BACKED_UP].sort()).toEqual([...listed].sort());
  });

  it("takes every settings file, and the Rust side has the same list", () => {
    // The key of the Hue Bridge stays on this Mac: a backup is a file you may share.
    // So do your own fonts: many may not be passed on.
    const staysHere = ["hue-bridge.json", "phone.json", "own-fonts.json"];
    const listed = STORED.filter((s) => s.place === "support" && !staysHere.includes(s.name)).map((s) => s.name);
    for (const name of staysHere) expect(BACKUP_FILES).not.toContain(name);
    expect([...BACKUP_FILES].sort()).toEqual([...listed].sort());
    const rust: string = readFileSync(new URL("../../src-tauri/src/backup.rs", import.meta.url), "utf8");
    const list = /pub const FILES: \[&str; \d+\] =\s*\[([^\]]*)\]/.exec(rust)?.[1] ?? "";
    const names = [...list.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    expect(names.sort()).toEqual([...BACKUP_FILES].sort());
  });
});
