// File names in what an agent wrote, such as `src/login.js:3`. Whether there is such a file is looked up
// only when it is opened (editor.rs). Pure functions: tests/files.test.mjs.

/** The endings by which a name without a folder counts as a file; `r.ok` and `list.map` are code. */
const ENDINGS =
  /^(?:astro|bat|c|cc|cfg|clj|cmd|conf|cpp|cs|css|csv|dart|env|ex|exs|go|gradle|h|hpp|htm|html|ini|java|js|json|jsonc|jsx|kt|kts|less|lock|lua|md|mdx|mjs|cjs|mts|cts|php|pl|prisma|proto|ps1|py|r|rb|rs|sass|scala|scss|sh|sql|svelte|svg|swift|tf|toml|ts|tsx|txt|vue|xml|yaml|yml|zig)$/i;

export interface FileAt {
  file: string;
  line: number | null;
}

/** The file that a piece of code names, and the line: `a/b.js`, `a/b.js:3`, `a/b.js:3:14` or `a/b.js:3-9`. */
export function fileAt(text: string): FileAt | null {
  const m = /^(?:\.[\\/])?([^\s:*?"'<>|()=,;`$]+?)(?::(\d{1,7})(?:[:-]\d+)?)?$/.exec(text);
  const file = m?.[1]?.replaceAll("\\", "/");
  if (!file || file.startsWith("/") || file.startsWith("-") || file.endsWith("/")) return null;
  const parts = file.split("/");
  if (parts.includes("..") || parts.includes("")) return null;
  const name = parts.at(-1)!;
  const ending = /\.([A-Za-z0-9]{1,8})$/.exec(name)?.[1];
  if (!ending || (parts.length === 1 && !ENDINGS.test(ending))) return null;
  return { file, line: m![2] ? Number(m![2]) : null };
}

/** The file under the pointer, as the element that shows it says; `path` goes from the inside out. */
export function fileUnder(path: EventTarget[]): FileAt | null {
  let line: number | null = null;
  for (const el of path) {
    if (!(el instanceof HTMLElement)) continue;
    // A line of the diff. The numbers of removed lines are those of the old file.
    if (line === null && el.dataset.line && !el.dataset.lineType?.includes("deletion")) line = Number(el.dataset.line) || null;
    if (el.dataset.file) return { file: el.dataset.file, line: Number(el.dataset.at) || line };
  }
  return null;
}
