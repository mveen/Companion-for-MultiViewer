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
} as const;

export type MessageKey = keyof typeof en;
