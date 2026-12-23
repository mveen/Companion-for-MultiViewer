// Texts about one driver, for "My driver" on the Mac and on the phone.
import { i18n } from "./i18n/i18n.svelte";
import { seconds, type Penalty } from "./race";

/** How the gap to a car develops, from `closingRate`. `threat`: that car is chasing you. */
export function trendText(rate: number | undefined, threat: boolean): string {
  if (rate === undefined) return "";
  if (Math.abs(rate) < 0.05) return i18n.t("driver.steady");
  const s = seconds(Math.abs(rate));
  if (threat) return i18n.t(rate > 0 ? "driver.threatClosing" : "driver.threatLosing", { s });
  return i18n.t(rate > 0 ? "driver.closing" : "driver.losing", { s });
}

export function penaltyText(p: Penalty): string {
  if (p.kind === "seconds") return i18n.t("driver.penaltySeconds", { n: p.seconds });
  return i18n.t(p.kind === "driveThrough" ? "driver.driveThrough" : "driver.stopGo");
}
