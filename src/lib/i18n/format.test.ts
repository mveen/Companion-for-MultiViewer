import { describe, expect, it } from "vitest";
import { formatClock, formatDateTime, intlLocale } from "./format";

// 9 Dec 2026, 13:50:07 UTC = 14:50:07 in Amsterdam: an afternoon, so AM/PM would show.
const t = Date.UTC(2026, 11, 9, 13, 50, 7);
const late = Date.UTC(2026, 11, 9, 23, 5, 0); // 00:05 in Amsterdam, never "24:05" or "12:05 AM"
const tz = "Europe/Amsterdam";

describe("international date and time", () => {
  it("writes English as British English", () => {
    expect(intlLocale("en")).toBe("en-GB");
    expect(intlLocale("nl")).toBe("nl-NL");
    expect(intlLocale("xx")).toBe("en-GB");
  });

  it("always uses a 24-hour clock", () => {
    expect(formatClock(t, "en", { timeZone: tz })).toBe("14:50");
    expect(formatClock(t, "nl", { timeZone: tz })).toBe("14:50");
    expect(formatClock(t, "en", { seconds: true, timeZone: tz })).toBe("14:50:07");
    expect(formatClock(late, "en", { timeZone: tz })).toBe("00:05");
    expect(formatClock(new Date(t), "en", { timeZone: tz })).not.toMatch(/AM|PM/i);
  });

  it("puts the day before the month", () => {
    expect(formatDateTime(t, "en", tz)).toBe("9 Dec 2026, 14:50");
    expect(formatDateTime(t, "nl", tz)).toMatch(/^9 dec 2026.*14:50$/);
  });
});
