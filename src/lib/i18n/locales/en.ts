// English is the source language. Every other language must provide exactly
// the same keys (enforced by TypeScript and by core.test.ts).
// Placeholders use {name} and must be identical in every language.
export const en = {
  "track.allClear": "Track clear",
  "track.yellow": "Yellow flag",
  "track.safetyCar": "Safety Car",
  "track.red": "Red flag",
  "track.virtualSafetyCar": "Virtual Safety Car",
  "track.virtualSafetyCarEnding": "VSC ending",
  "track.unknown": "Unknown",

  // Session status values as sent by F1 (shown as-is when no translation exists).
  "session.Inactive": "Inactive",
  "session.Started": "In progress",
  "session.Aborted": "Aborted",
  "session.Finished": "Finished",
  "session.Finalised": "Finalised",
  "session.Ends": "Ended",

  "status.connecting": "Connecting…",
  "status.noSession": "No session",
  "status.noSessionHint": "Open Live Timing or a replay in MultiViewer",
  "status.waiting": "Waiting for MultiViewer",
  "status.waitingDetail": "Cannot reach MultiViewer: {reason}",

  // The message text itself comes from race control and is not translated.
  "raceControl.lap": "Lap {lap}",

  "sectors.sector": "Sector {n}",
  "sectors.clear": "Clear",
  "sectors.yellow": "Yellow",
  "sectors.doubleYellow": "Double yellow",

  "crash.title": "Possible crash",
  "crash.example": "Example DRIVER",
  "crash.moveHint": "Drag to move, use the corner to resize",

  "config.title": "Companion for MultiViewer",
  "config.status.connected": "Connected to MultiViewer",
  "config.windows": "Windows",
  "config.open": "Open",
  "config.close": "Close",
  "config.windowsHint": "Drag a window to move it. Hover over it and use the handle in the bottom-right corner to resize it.",
  "config.window.main": "Track status",
  "config.window.main.hint": "Clear, yellow, Safety Car or red flag",
  "config.window.racecontrol": "Race control message",
  "config.window.racecontrol.hint": "New race control messages, shown briefly over the video",
  "config.window.sectors": "Sector overview",
  "config.window.sectors.hint": "Flag status of every track sector",
  "config.window.crash": "Crash detection",
  "config.window.crash.hint": "Invisible until a car stops on track; then flashes the driver's name for 6 seconds",
  "config.crashMove": "Position the crash window",
  "config.crashMoveHint": "Shows the window so you can drag and resize it over another window. Turn it off when it is in place: the window is then invisible and lets clicks through.",
  "config.settings": "Settings",
  "config.displaySeconds": "Race control message visible for (seconds)",
  "config.testMessage": "Show test message",
  "config.showLap": "Show lap number in the race control message",
  "config.sectorCount": "Sectors shown",
  "config.sectorCountHint": "Grows by itself when a higher sector is reported.",
  "config.language": "Language",
} as const;

export type MessageKey = keyof typeof en;
