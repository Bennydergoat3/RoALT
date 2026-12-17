import { readFileSync } from "node:fs";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// Tauri expects a fixed port and must not have its output cleared.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  build: {
    target: "es2022",
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (id.includes("node_modules/react/") || id.includes("node_modules/react-dom/") || id.includes("node_modules/scheduler/")) return "react-vendor";
          if (id.includes("node_modules/motion") || id.includes("node_modules/framer-motion")) return "motion-vendor";
          if (id.includes("node_modules/@tanstack/")) return "query-vendor";
        },
      },
    },
  },
  define: { "import.meta.env.APP_VERSION": JSON.stringify(process.env.ROALT_QA_VERSION ?? JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8")).version) },
});
