import { describe, expect, it } from "vitest";
import { TILE_ICONS } from "./configIcons";
import { iconPath } from "./iconPath";

describe("tile icons", () => {
  it("drops Tabler's size square and joins the paths", () => {
    const svg = `<svg><path stroke="none" d="M0 0h24v24H0z" fill="none" />\n<path d="M12 9v4" />\n<path d="M12 16h.01" /></svg>`;
    expect(iconPath(svg)).toBe("M12 9v4 M12 16h.01");
  });

  it("has a drawing for every tile", () => {
    for (const [tile, d] of Object.entries(TILE_ICONS)) {
      expect(d, tile).toMatch(/^M/);
      expect(d, tile).not.toContain("M0 0h24v24H0z");
    }
  });
});
