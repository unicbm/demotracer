/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { runtimeCatalogs } from "./scripts/runtime-catalog-plugin.ts";

export default defineConfig({
  plugins: [react(), runtimeCatalogs()],
  clearScreen: false,
  // Build only imported product assets; never copy local public files or load local env files.
  publicDir: false,
  envDir: false,
  envPrefix: [],
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
  },
  build: {
    target: "es2022",
    sourcemap: false,
    emptyOutDir: true,
  },
});
