import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    environment: "node",
    include: ["src/**/*.test.{ts,tsx}"],
    testTimeout: 300_000,
    maxConcurrency: 2, // 既定の 5 だと、画面の検査が node を 10 本並べ、手元の PC のメモリを使い切る
  },
});
