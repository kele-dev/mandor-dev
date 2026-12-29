import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { fileURLToPath } from "node:url";

// Tauri serves the built files itself; the dev server is only for `npm run tauri dev`.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
    // The About page reads CHANGELOG.md, one folder up.
    fs: { allow: [".."] },
  },
  resolve: {
    // The diff viewer (@pierre/diffs) loads grammars from `shiki/langs`, which lists all
    // ~330 of Shiki's languages. Point it at our short list instead.
    alias: [
      {
        find: /^shiki\/langs$/,
        replacement: fileURLToPath(new URL("./src/lib/diff/langs.ts", import.meta.url)),
      },
      {
        find: /^@pierre\/highlights\/themes\/loader$/,
        replacement: fileURLToPath(new URL("./src/lib/diff/themes.ts", import.meta.url)),
      },
      {
        find: /^@pierre\/theming\/themes$/,
        replacement: fileURLToPath(new URL("./src/lib/diff/pierre-themes.ts", import.meta.url)),
      },
    ],
  },
  // The thread that colors diffs loads only what it needs of the library.
  worker: { format: "es" },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    // WebView2 on Windows 10/11 is Chromium-based.
    target: "chrome111",
    outDir: "dist",
    emptyOutDir: true,
  },
});
