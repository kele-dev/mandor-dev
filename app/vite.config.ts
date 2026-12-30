import { defineConfig, type Plugin } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { fileURLToPath } from "node:url";

// Diff highlighting executes inside worker.ts; stub heavy highlighter/WASM/grammar modules in the
// main bundle so Vite emits them once (for the worker) instead of duplicating ~2.8 MB.
function workerOnlyHighlighter(): Plugin {
  const stubs: Record<string, string> = {
    "shiki/langs": "export const bundledLanguages = {};",
    "shiki/wasm": "export default undefined;",
    "shiki/engine/oniguruma":
      'export const createOnigurumaEngine = () => { throw new Error("highlighting runs in worker"); };',
    "shiki/engine/javascript":
      'export const createJavaScriptRegexEngine = () => { throw new Error("highlighting runs in worker"); };',
    "@pierre/highlights": [
      'export const codeToTokens = () => { throw new Error("highlighting runs in worker"); };',
      "export const isSupportedLanguage = () => false;",
      "export const registerLanguages = () => {};",
      'export class LiveTokenizer { constructor() { throw new Error("highlighting runs in worker"); } }',
    ].join("\n"),
    "@pierre/highlights/themes/loader": "export default {};",
  };
  const langsPath = fileURLToPath(new URL("./src/lib/diff/langs.ts", import.meta.url)).replaceAll("\\", "/");
  return {
    name: "mandor-worker-only-highlighter",
    enforce: "pre",
    resolveId(id) {
      if (this.environment?.name === "worker") return null;
      const norm = id.replaceAll("\\", "/");
      if (norm === langsPath || norm === "shiki/langs") return "\0mandor-stub:shiki/langs";
      return id in stubs ? `\0mandor-stub:${id}` : null;
    },
    load(id) {
      if (!id.startsWith("\0mandor-stub:")) return null;
      return stubs[id.slice("\0mandor-stub:".length)] ?? null;
    },
  };
}

// Tauri serves the built files itself; the dev server is only for `npm run tauri dev`.
export default defineConfig({
  plugins: [workerOnlyHighlighter(), svelte()],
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
