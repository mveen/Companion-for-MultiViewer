// @ts-expect-error type error without @types/node package
import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { translate } from "./i18n/core";
import { menuTexts } from "./menuTexts";

const rust: string = readFileSync(new URL("../../src-tauri/src/app_menu.rs", import.meta.url), "utf8");

it("the menu bar starts with the same English texts as the locale file", () => {
  const list = /const ENGLISH[^=]*= &\[([\s\S]*?)\n\];/.exec(rust)![1];
  const english = Object.fromEntries([...list.matchAll(/\("([^"]+)", "([^"]+)"\)/g)].map((m) => [m[1], m[2]]));
  expect(menuTexts((key) => translate("en", key))).toEqual(english);
});

it("every text the menu bar asks for exists", () => {
  const known = Object.keys(menuTexts((key) => translate("en", key)));
  const asked = [...rust.matchAll(/\btext\("(\w+)"\)/g)].map((m) => m[1]);
  expect(asked.length).toBeGreaterThan(20);
  expect(known).toEqual(expect.arrayContaining(asked));
});
