// Which sentence a data window shows while it has nothing to display.
import type { Connection } from "./live.svelte";

export function waitingKey(connection: Connection | null, hasData: boolean) {
  if (connection?.kind === "disconnected") return "status.waiting" as const;
  if (connection?.kind === "waitingForSession") return "status.noSession" as const;
  if (connection === null) return "status.connecting" as const;
  return hasData ? null : ("panel.waitingData" as const);
}

export const TYRE_COLOURS: Record<string, string> = {
  SOFT: "#e5090a",
  MEDIUM: "#f0d62a",
  HARD: "#ffffff",
  INTERMEDIATE: "#00a651",
  WET: "#1e73be",
};
