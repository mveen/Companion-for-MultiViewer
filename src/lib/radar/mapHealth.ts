// Whether the base map is complete, judged from the map library's events.
// Pure logic, covered by mapHealth.test.ts.

export function createMapHealth(report: (failed: boolean) => void) {
  let errored = false;
  return {
    /** Something did not load. */
    error() {
      errored = true;
      report(true);
    },
    /** A fresh attempt starts: earlier errors no longer count. */
    retry() {
      errored = false;
    },
    /** The map has nothing left to load. */
    idle(styleLoaded: boolean) {
      if (styleLoaded && !errored) report(false);
    },
  };
}
