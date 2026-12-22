// Texts about the director that both its window and the settings window show.
import { URGENT, type Trigger } from "./director";
import { i18n } from "./i18n/i18n.svelte";
import type { MessageKey } from "./i18n/locales/en";
import { seconds } from "./race";

/** The name of a reason, as on its switch. */
export function triggerText(t: Trigger, nowGap: number): string {
  return t === "battle" || t === "teammates"
    ? i18n.t(`director.trigger.${t}`, { s: seconds(nowGap) })
    : i18n.t(`director.trigger.${t}` as MessageKey);
}

/** "Right away" or "After 20 s". Nothing for the turns when nothing happens. */
export function whenText(t: Trigger): string {
  if (t === "quiet") return "";
  return i18n.t(URGENT.includes(t) ? "director.help.urgent" : "director.help.waits");
}
