// Finds the largest font size at which text still fits. Pure (the browser part
// is passed in as `fits`), so it is covered by fit.test.ts.

export type FitOptions = {
  /** Smallest size to use, in px. Returned when nothing bigger fits. */
  min: number;
  /** Largest size to try, in px. */
  max: number;
  /** True if the text fits at this size. Should be true for small sizes and false for large ones. */
  fits: (px: number) => boolean;
};

export function fitFontSize({ min, max, fits }: FitOptions): number {
  let low = Math.floor(min);
  let high = Math.floor(max);
  if (!(high > low)) return low;
  if (fits(high)) return high;
  // Invariant: `low` is the best known answer, `high` is known not to fit.
  while (high - low > 1) {
    const mid = Math.floor((low + high) / 2);
    if (fits(mid)) low = mid;
    else high = mid;
  }
  return low;
}
