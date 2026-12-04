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
  "sectors.slippery": "Slippery",
  "sectors.waiting": "Waiting for circuit data",

  "placing.hint": "Drag to move · drag edges to resize · Esc to lock",
  "placing.done": "Done",
  "window.racecontrol": "Race control message",
  "window.crash": "Crash detection",
  "raceControl.example": "Example race control message",
  "raceControl.exampleSub": "Shown for a few seconds over the video",
  "window.main": "Track status",
  "window.sectors": "Sector overview",
  "crash.title": "Possible crash",
  "crash.example": "Example DRIVER",


  "config.title": "Companion for MultiViewer",
  "config.status.connected": "Connected to MultiViewer",
  "config.windows": "Windows",
  "config.open": "Open",
  "config.close": "Close",
  "config.windowsHint": "Every window opens in a yellow frame: drag it to move it, drag its edges to resize it, then press Esc or click Done. Click a locked window to unlock it again. Locked windows also catch clicks where they are invisible, so you cannot operate MultiViewer underneath them. \"Lock all\" locks every yellow frame at once.",
  "config.openAll": "Open all",
  "config.lockAll": "Lock all",
  "config.closeAll": "Close all",
  "config.place": "Place",
  "config.window.main": "Track status",
  "config.window.main.hint": "Clear, yellow, Safety Car or red flag",
  "config.window.racecontrol": "Race control message",
  "config.window.racecontrol.hint": "New race control messages, shown briefly over the video",
  "config.window.sectors": "Sector overview",
  "config.window.sectors.hint": "Session time left, track status and flags or slippery surface per sector",
  "config.window.crash": "Crash detection",
  "config.window.crash.hint": "Invisible until a car stops on track; then flashes the driver's name; it stays up to 30 seconds, or until the car drives off",
  "config.settings": "Settings",
  "config.displaySeconds": "Race control message visible for (seconds)",
  "config.testMessage": "Show test message",
  "config.showLap": "Show lap number in the race control message",
  "config.language": "Language",
} as const;

export type MessageKey = keyof typeof en;
