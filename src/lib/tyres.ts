// The tyre wear window and the tyre line in "My driver": types of the board the
// core sends (tyres.rs) and the small pure helpers around it. Covered by tyres.test.ts.

export type Trend = "collecting" | "steady" | "rising" | "cliff";
export type Rule = "done" | "needed" | "wet";

export type WearPoint = { lap: number; delta: number; traffic: boolean; cliff: boolean };

export type TyreRow = {
  number: string;
  tla: string;
  name: string;
  colour: string;
  position: number;
  compound: string;
  new: boolean | null;
  age: number | null;
  /** Seconds per lap slower, corrected for fuel. */
  loss: number | null;
  cleanLaps: number;
  trend: Trend;
  /** With "rising" and "cliff": seconds per lap over the last laps. */
  trendRate: number | null;
  points: WearPoint[];
  /** Only in a race (not a sprint). */
  rule: Rule | null;
};

export type TyreBoard = {
  lap: number | null;
  totalLaps: number | null;
  /** A race (not a sprint): the two-compound rule applies. */
  rule: boolean;
  fuelPerLap: number;
  rows: TyreRow[];
};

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
