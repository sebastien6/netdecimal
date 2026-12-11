import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    benchmark: { include: ["bench/**/*.bench.ts"] },
    testTimeout: 300_000,
    coverage: { include: ["ts/**"], reporter: ["text", "json-summary", ["lcov", { projectRoot: ".." }]] },
  },
});
