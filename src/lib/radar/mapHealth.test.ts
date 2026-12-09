import { describe, expect, it } from "vitest";
import { createMapHealth } from "./mapHealth";

function setup() {
  const seen: boolean[] = [];
  return { seen, health: createMapHealth((failed) => seen.push(failed)) };
}

describe("map health", () => {
  it("stays failed when the map settles after an error", () => {
    const { seen, health } = setup();
    health.error();
    health.idle(true);
    expect(seen).toEqual([true]);
  });

  it("recovers when a new attempt loads completely", () => {
    const { seen, health } = setup();
    health.error();
    health.retry();
    health.idle(true);
    expect(seen).toEqual([true, false]);
  });

  it("does not report success without a style", () => {
    const { seen, health } = setup();
    health.retry();
    health.idle(false);
    expect(seen).toEqual([]);
  });
});
