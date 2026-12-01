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

  "sectors.sector": "Sector {n}",
  "sectors.clear": "Vrij",
  "sectors.yellow": "Geel",
  "sectors.doubleYellow": "Dubbel geel",

  "config.title": "Companion for MultiViewer",
  "config.status.connected": "Verbonden met MultiViewer",
  "config.windows": "Vensters",
  "config.open": "Openen",
  "config.close": "Sluiten",
  "config.windowsHint": "Sleep een venster om het te verplaatsen. Ga er met de muis boven staan en gebruik het hoekje rechtsonder om het formaat aan te passen.",
  "config.window.main": "Baanstatus",
  "config.window.main.hint": "Vrij, geel, Safety Car of rode vlag",
  "config.window.racecontrol": "Race control-bericht",
  "config.window.racecontrol.hint": "Laatste bericht van de wedstrijdleiding, op een transparante achtergrond",
  "config.window.sectors": "Sectoroverzicht",
  "config.window.sectors.hint": "Vlagstatus van elke baansector",
  "config.settings": "Instellingen",
  "config.maxLines": "Race control-bericht",
  "config.maxLines.one": "1 regel",
  "config.maxLines.two": "2 regels",
  "config.showLap": "Rondenummer tonen in het race control-bericht",
  "config.sectorCount": "Getoonde sectoren",
  "config.sectorCountHint": "Groeit vanzelf als een hogere sector wordt gemeld.",
  "config.language": "Taal",
};
