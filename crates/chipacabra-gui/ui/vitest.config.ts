import solid from "@solidjs/vite-plugin";
import { defineConfig } from "vitest/config";
import { lucideSolidCompat } from "./lucide-compat.ts";

export default defineConfig({
  plugins: [lucideSolidCompat(), solid()],
  resolve: {
    alias: {
      "solid-js/web": "@solidjs/web",
    },
  },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.{ts,tsx}"],
    coverage: {
      provider: "v8",
      reporter: ["text"],
      include: ["src/**/*.{ts,tsx}"],
      exclude: ["src/index.tsx", "src/**/*.test.{ts,tsx}"],
      thresholds: {
        statements: 99,
        branches: 98,
        functions: 98,
        lines: 100,
      },
    },
  },
});
