import { describe, expect, it } from "vitest";
import { everyOf } from "./everyOf";

type Flag = "red" | "yellow";

describe("everyOf", () => {
  // The refusals are checked by `npm run check`: it fails when one of these is no error any more.
  it("only takes a complete list without unknown values", () => {
    expect(everyOf<Flag>()(["yellow", "red"])).toEqual(["yellow", "red"]);
    // @ts-expect-error "yellow" is missing
    everyOf<Flag>()(["red"]);
    // @ts-expect-error "blue" does not exist
    everyOf<Flag>()(["red", "yellow", "blue"]);
  });
});
