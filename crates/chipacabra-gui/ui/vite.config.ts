import { defineConfig } from "vite";
import solid from "@solidjs/vite-plugin";
import { lucideSolidCompat } from "./lucide-compat.ts";

export default defineConfig({
  plugins: [lucideSolidCompat(), solid()],
  resolve: {
    alias: {
      "solid-js/web": "@solidjs/web",
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    target: "es2022",
  },
});
