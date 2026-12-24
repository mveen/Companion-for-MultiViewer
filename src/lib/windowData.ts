// Which sentence a data window shows while it has nothing to display.
import type { ConnectionState } from "./coreTypes";

export function waitingKey(connection: ConnectionState | null, hasData: boolean) {
  if (connection?.kind === "disconnected") return "status.waiting" as const;
  if (connection?.kind === "waitingForSession") return "status.noSession" as const;
  if (connection === null) return "status.connecting" as const;
  return hasData ? null : ("panel.waitingData" as const);
}

/** Named in theme.css. */
export const TYRE_COLOURS: Record<string, string> = {
  SOFT: "var(--tyre-soft)",
  MEDIUM: "var(--tyre-medium)",
  HARD: "var(--tyre-hard)",
  INTERMEDIATE: "var(--tyre-intermediate)",
  WET: "var(--tyre-wet)",
};
