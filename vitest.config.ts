import { defineConfig } from "vitest/config";

// Separate from vite.config.js so tests of plain TypeScript don't need SvelteKit.
export default defineConfig({
  test: { include: ["src/**/*.test.ts"] },
});
