import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    environment: "node",
    include: ["src/**/*.test.{ts,tsx}"],
    testTimeout: 300_000,
    hookTimeout: 300_000, // 画面の検査は、準備でアプリを組み立てる。混んだ hosted では既定の 10 秒を超える
    // 画面の検査は、1 つにつき node を 2 本（1 本で最大約 1 GB）起こす。手元は、ほかの作業のメモリを残す。hosted は 4 CPU・16 GB を使い切る
    maxConcurrency: process.env.CI ? 4 : 2,
  },
});
