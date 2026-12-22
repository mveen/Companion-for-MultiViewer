// Each window may only call the app commands it uses (src-tauri/capabilities).
// A command without permission fails silently for the user, so this checks both
// ways: nothing missing, and nothing more than needed.
// @ts-expect-error type error without @types/node package
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const root = new URL("../../", import.meta.url);
const read = (path: string): string => readFileSync(new URL(path, root), "utf8");

const handler = /generate_handler!\[([^\]]+)\]/.exec(read("src-tauri/src/lib.rs"))![1];
const COMMANDS = [...handler.matchAll(/(\w+)\s*(?:,|$)/gm)].map((m) => m[1]).sort();

const conf = JSON.parse(read("src-tauri/tauri.conf.json"));
const windows: { label: string; url: string }[] = conf.app.windows;

const granted = new Map<string, Set<string>>(windows.map((w) => [w.label, new Set<string>()]));
for (const file of readdirSync(new URL("src-tauri/capabilities", root)) as string[]) {
  const capability = JSON.parse(read(`src-tauri/capabilities/${file}`));
  for (const label of capability.windows as string[]) {
    for (const permission of capability.permissions as string[]) {
      if (permission.startsWith("allow-")) granted.get(label)!.add(permission.slice(6).replaceAll("-", "_"));
    }
  }
}

/** The file an import points at, or null for a package. */
function resolve(from: string, to: string): string | null {
  if (!to.startsWith(".")) return null;
  const base = new URL(to, new URL(from, root)).pathname.slice(root.pathname.length);
  return [base, `${base}.ts`, `${base}/index.ts`].find((p) => /\.\w+$/.test(p) && existsSync(new URL(p, root))) ?? null;
}

/** The commands named in a page and in everything it imports. */
function used(page: string): Set<string> {
  const seen = new Set<string>();
  const found = new Set<string>();
  const todo = [page, "src/routes/+layout.svelte"];
  while (todo.length > 0) {
    const file = todo.pop()!;
    if (seen.has(file)) continue;
    seen.add(file);
    const text = read(file);
    // Any quoted command name, not only invoke("…"): a name can be passed on as a variable.
    if (text.includes("invoke")) for (const [, name] of text.matchAll(/"(\w+)"/g)) if (COMMANDS.includes(name)) found.add(name);
    for (const [, to] of text.matchAll(/(?:from|import)\s*\(?\s*"([^"]+)"/g)) {
      const next = resolve(file, to);
      if (next && /\.(ts|svelte)$/.test(next)) todo.push(next);
    }
  }
  return found;
}

describe("window permissions", () => {
  it("build.rs lists exactly the commands of the app", () => {
    const list = /COMMANDS: &\[&str\] = &\[([^\]]+)\]/.exec(read("src-tauri/build.rs"))![1];
    expect([...list.matchAll(/"(\w+)"/g)].map((m) => m[1]).sort()).toEqual(COMMANDS);
  });

  it.each(windows.map((w) => [w.label, w.url]))("%s may call exactly the commands it uses", (label, url) => {
    expect([...granted.get(label)!].sort()).toEqual([...used(`src/routes${url}/+page.svelte`)].sort());
  });

  it("only the configuration window can read, write or restore settings files", () => {
    for (const [label, commands] of granted) {
      if (label === "config") continue;
      for (const c of ["read_settings_files", "save_backup", "open_backup", "apply_backup", "restart_app"]) {
        expect(commands.has(c), `${label}: ${c}`).toBe(false);
      }
    }
  });
});
