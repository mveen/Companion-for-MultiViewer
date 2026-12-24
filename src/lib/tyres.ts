// The tyre wear window and the tyre line in "My driver": types of the board the
// core sends (tyres.rs) and the small pure helpers around it. Covered by tyres.test.ts.
import type { TyreBoard, TyreRow, WearPoint } from "./coreTypes";

export type { TyreBoard, TyreRow } from "./coreTypes";

/** "+0.04 s": two decimals, because wear is a few hundredths per lap. */
export function lossText(loss: number): string {
  const v = Math.abs(loss) < 0.005 ? 0 : loss;
  return `${v < 0 ? "−" : "+"}${Math.abs(v).toFixed(2)} s`;
}

/** "+0.6": one decimal, for the rate of a cliff or rising wear. */
export function rateText(rate: number): string {
  return `+${Math.max(0, rate).toFixed(1)}`;
}

/** The line of the small chart: one point per lap, x by lap, y by delta (higher = slower). */
export function sparkPath(points: readonly WearPoint[], width: number, height: number): { d: string; dots: { x: number; y: number; cliff: boolean; traffic: boolean }[] } {
  if (points.length === 0) return { d: "", dots: [] };
  const pad = 3;
  const first = points[0].lap;
  const last = points[points.length - 1].lap;
  const span = Math.max(1, last - first);
  // At least one second high, so a steady stint looks flat and a cliff stands out.
  const top = Math.max(1, ...points.map((p) => p.delta));
  const dots = points.map((p) => ({
    x: pad + ((p.lap - first) / span) * (width - 2 * pad),
    y: height - pad - (Math.max(0, p.delta) / top) * (height - 2 * pad),
    cliff: p.cliff,
    traffic: p.traffic,
  }));
  const d = dots.map((p, i) => `${i ? "L" : "M"}${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join("");
  return { d, dots };
}

/** The row of one driver, or null. */
export function rowFor(board: TyreBoard | null, number: string): TyreRow | null {
  return board?.rows.find((r) => r.number === number) ?? null;
}
