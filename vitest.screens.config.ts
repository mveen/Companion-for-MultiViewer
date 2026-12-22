import { defineConfig } from "vitest/config";

// The screen tests: open every window in a real browser. They need `npm run build`
// first and Chrome, so they are not part of `npm test`.
export default defineConfig({
  test: { include: ["src/screens/*.spec.ts"], testTimeout: 30_000, hookTimeout: 60_000 },
});
