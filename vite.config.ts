import { resolve } from "node:path";
import { defineConfig } from "vite";

// Two small windows: the area picker (index.html) and the record bar (bar.html).
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: "es2022",
    rollupOptions: {
      input: { picker: resolve(__dirname, "index.html"), bar: resolve(__dirname, "bar.html") },
    },
  },
});
