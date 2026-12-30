// The languages the diff viewer highlights. vite.config.ts points `shiki/langs` here in the worker,
// so the app ships these grammars instead of Shiki's ~13 MB of them. A file in any other language
// shows as plain text (see DiffViewer.svelte).
import { LANG_ALIASES, canHighlight, type SupportedLang } from "./supported.ts";

type Loader = () => Promise<{ default: unknown }>;

const LANGS: Record<SupportedLang, Loader> = {
  bat: () => import("@shikijs/langs/bat"),
  c: () => import("@shikijs/langs/c"),
  csharp: () => import("@shikijs/langs/csharp"),
  css: () => import("@shikijs/langs/css"),
  docker: () => import("@shikijs/langs/docker"),
  go: () => import("@shikijs/langs/go"),
  html: () => import("@shikijs/langs/html"),
  ini: () => import("@shikijs/langs/ini"),
  java: () => import("@shikijs/langs/java"),
  javascript: () => import("@shikijs/langs/javascript"),
  json: () => import("@shikijs/langs/json"),
  jsonc: () => import("@shikijs/langs/jsonc"),
  jsx: () => import("@shikijs/langs/jsx"),
  markdown: () => import("@shikijs/langs/markdown"),
  powershell: () => import("@shikijs/langs/powershell"),
  python: () => import("@shikijs/langs/python"),
  rust: () => import("@shikijs/langs/rust"),
  scss: () => import("@shikijs/langs/scss"),
  shellscript: () => import("@shikijs/langs/shellscript"),
  sql: () => import("@shikijs/langs/sql"),
  svelte: () => import("@shikijs/langs/svelte"),
  toml: () => import("@shikijs/langs/toml"),
  tsx: () => import("@shikijs/langs/tsx"),
  typescript: () => import("@shikijs/langs/typescript"),
  xml: () => import("@shikijs/langs/xml"),
  yaml: () => import("@shikijs/langs/yaml"),
};

export const bundledLanguages: Record<string, Loader> = { ...LANGS };
for (const [alias, id] of Object.entries(LANG_ALIASES)) bundledLanguages[alias] = LANGS[id];

export { canHighlight };
