import { configDefaults, defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    // Playwright's specs run with Playwright, not Vitest
    exclude: [...configDefaults.exclude, "e2e/**"],
  },
});
