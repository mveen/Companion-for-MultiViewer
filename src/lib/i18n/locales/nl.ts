import type { MessageKey } from "./en";

// Dutch. Not used by default; selectable with setLocale("nl").
export const nl: Record<MessageKey, string> = {
  "track.allClear": "Baan vrij",
  "track.yellow": "Gele vlag",
  "track.safetyCar": "Safety Car",
  "track.red": "Rode vlag",
  "track.virtualSafetyCar": "Virtual Safety Car",
  "track.virtualSafetyCarEnding": "VSC eindigt",
  "track.unknown": "Onbekend",

  "session.Inactive": "Niet actief",
  "session.Started": "Bezig",
  "session.Aborted": "Afgebroken",
  "session.Finished": "Afgelopen",
  "session.Finalised": "Definitief",
  "session.Ends": "Einde",

  "status.connecting": "Verbinden…",
  "status.noSession": "Geen sessie",
  "status.noSessionHint": "Open Live Timing of een replay in MultiViewer",
  "status.waiting": "Wacht op MultiViewer",
  "status.waitingDetail": "MultiViewer niet bereikbaar: {reason}",

  "raceControl.empty": "Nog geen berichten",
  "raceControl.lap": "Ronde {lap}",
};
