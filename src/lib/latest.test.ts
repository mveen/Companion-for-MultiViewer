import { beforeEach, describe, expect, it } from "vitest";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pull } from "../../tools/latest.mjs";

/** The owner's folder, one commit behind a `main` in which both package files changed. */
describe("getting the newest version to build", () => {
  let mine = "";
  const git = (folder: string, ...args: string[]) =>
    execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.org", ...args], { cwd: folder, stdio: "pipe" });
  const write = (folder: string, file: string, text: string) => writeFileSync(join(folder, file), text);
  const read = (file: string) => readFileSync(join(mine, file), "utf8");

  beforeEach(() => {
    const top = mkdtempSync(join(tmpdir(), "latest-"));
    const theirs = join(top, "theirs");
    mine = join(top, "mine");
    git(top, "init", "-q", "-b", "main", theirs);
    for (const file of ["package.json", "package-lock.json", "notes.md"]) write(theirs, file, "old\n");
    git(theirs, "add", ".");
    git(theirs, "commit", "-qm", "one");
    git(top, "clone", "-q", theirs, mine);
    for (const file of ["package.json", "package-lock.json"]) write(theirs, file, "new\n");
    git(theirs, "commit", "-qam", "two");
  });

  it("pulls although npm changed package-lock.json, and keeps other changes", () => {
    write(mine, "package-lock.json", "by npm\n");
    write(mine, "notes.md", "my own\n");
    pull(mine);
    expect(read("package-lock.json")).toBe("new\n");
    expect(read("notes.md")).toBe("my own\n");
  });

  it("switches to main first", () => {
    git(mine, "switch", "-qc", "try-out");
    write(mine, "package-lock.json", "by npm\n");
    pull(mine);
    expect(read("package-lock.json")).toBe("new\n");
  });

  it("stops and keeps both files when package.json was changed as well", () => {
    write(mine, "package.json", "my own\n");
    write(mine, "package-lock.json", "my own\n");
    expect(() => pull(mine)).toThrow();
    expect(read("package-lock.json")).toBe("my own\n");
  });
});
