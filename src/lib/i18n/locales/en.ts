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
  "raceControl.empty": "No messages yet",
  "raceControl.lap": "Lap {lap}",

  "sectors.sector": "Sector {n}",
  "sectors.clear": "Clear",
  "sectors.yellow": "Yellow",
  "sectors.doubleYellow": "Double yellow",

  "config.title": "Companion for MultiViewer",
  "config.status.connected": "Connected to MultiViewer",
  "config.windows": "Windows",
  "config.open": "Open",
  "config.close": "Close",
  "config.windowsHint": "Drag a window to move it. Hover over it and use the handle in the bottom-right corner to resize it.",
  "config.window.main": "Track status",
  "config.window.main.hint": "Clear, yellow, Safety Car or red flag",
  "config.window.racecontrol": "Race control message",
  "config.window.racecontrol.hint": "Latest message from race control, on a transparent background",
  "config.window.sectors": "Sector overview",
  "config.window.sectors.hint": "Flag status of every track sector",
  "config.settings": "Settings",
  "config.maxLines": "Race control message",
  "config.maxLines.one": "1 line",
  "config.maxLines.two": "2 lines",
  "config.showLap": "Show lap number in the race control message",
  "config.sectorCount": "Sectors shown",
  "config.sectorCountHint": "Grows by itself when a higher sector is reported.",
  "config.language": "Language",
} as const;

export type MessageKey = keyof typeof en;
