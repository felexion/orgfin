// SPDX-License-Identifier: GPL-3.0-or-later
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  // The port tauri.conf.json expects.
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
    // The Help page reads the User Manual from docs/.
    fs: { allow: [".", "../docs"] },
  },
  // WebView2 is evergreen Chromium.
  build: { target: "chrome120", chunkSizeWarningLimit: 1500 },
});
