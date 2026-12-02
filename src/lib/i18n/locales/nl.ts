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

  "raceControl.lap": "Ronde {lap}",

  "sectors.sector": "Sector {n}",
  "sectors.clear": "Vrij",
  "sectors.yellow": "Geel",
  "sectors.doubleYellow": "Dubbel geel",

  "crash.moveDone": "Klaar",
  "crash.title": "Mogelijke crash",
  "crash.example": "Voorbeeld COUREUR",
  "crash.moveHint": "Sleep om te verplaatsen · sleep de randen om het formaat te wijzigen · Esc om vast te zetten",


  "config.title": "Companion for MultiViewer",
  "config.status.connected": "Verbonden met MultiViewer",
  "config.windows": "Vensters",
  "config.open": "Openen",
  "config.close": "Sluiten",
  "config.windowsHint": "Sleep een venster om het te verplaatsen. Ga er met de muis boven staan en gebruik het hoekje rechtsonder om het formaat aan te passen.",
  "config.window.main": "Baanstatus",
  "config.window.main.hint": "Vrij, geel, Safety Car of rode vlag",
  "config.window.racecontrol": "Race control-bericht",
  "config.window.racecontrol.hint": "Nieuwe berichten van de wedstrijdleiding, kort in beeld over de video",
  "config.window.sectors": "Sectoroverzicht",
  "config.window.sectors.hint": "Vlagstatus van elke baansector",
  "config.window.crash": "Crashdetectie",
  "config.window.crash.hint": "Onzichtbaar tot een auto stilvalt op de baan; toont dan 6 seconden knipperend de naam van de coureur",
  "config.crashMove": "Plek en grootte van het crashvenster",
  "config.crashMoveHint": "Toont het venster: sleep het over een ander venster, sleep de randen of hoeken om het formaat aan te passen en druk dan op Esc. Het is dan onzichtbaar en laat klikken door. Wordt onthouden voor de volgende start.",
  "config.crashMoveStop": "Vastzetten (Esc)",
  "config.crashMoveStart": "Venster plaatsen",
  "config.settings": "Instellingen",
  "config.displaySeconds": "Race control-bericht zichtbaar (seconden)",
  "config.testMessage": "Testbericht tonen",
  "config.showLap": "Rondenummer tonen in het race control-bericht",
  "config.sectorCount": "Getoonde sectoren",
  "config.sectorCountHint": "Groeit vanzelf als een hogere sector wordt gemeld.",
  "config.language": "Taal",
};
