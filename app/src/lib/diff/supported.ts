// Supported language ids and aliases for diff highlighting without importing grammar chunks.
export const SUPPORTED_LANGS = [
  "bat",
  "c",
  "csharp",
  "css",
  "docker",
  "go",
  "html",
  "ini",
  "java",
  "javascript",
  "json",
  "jsonc",
  "jsx",
  "markdown",
  "powershell",
  "python",
  "rust",
  "scss",
  "shellscript",
  "sql",
  "svelte",
  "toml",
  "tsx",
  "typescript",
  "xml",
  "yaml",
] as const;

export type SupportedLang = (typeof SUPPORTED_LANGS)[number];

export const LANG_ALIASES: Record<string, SupportedLang> = {
  batch: "bat",
  cmd: "bat",
  "c#": "csharp",
  cs: "csharp",
  dockerfile: "docker",
  properties: "ini",
  js: "javascript",
  cjs: "javascript",
  mjs: "javascript",
  md: "markdown",
  ps: "powershell",
  ps1: "powershell",
  pwsh: "powershell",
  py: "python",
  rs: "rust",
  bash: "shellscript",
  sh: "shellscript",
  shell: "shellscript",
  zsh: "shellscript",
  ts: "typescript",
  cts: "typescript",
  mts: "typescript",
  yml: "yaml",
};

const SUPPORTED_SET = new Set<string>([...SUPPORTED_LANGS, ...Object.keys(LANG_ALIASES)]);

/** Whether the viewer can highlight this language id. */
export function canHighlight(lang: string): boolean {
  return SUPPORTED_SET.has(lang);
}
