// Web addresses in what an agent wrote. Pure functions: tests/web.test.mjs.

/** The full address, as the browser gets it: the name of the site in plain letters. Null when it is no web page. */
export function webAddress(text: string): string | null {
  if (text.length > 2000 || !/^https?:\/\//i.test(text)) return null;
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    return null;
  }
  // "https://bank.example@evil.example" goes to the second one.
  if (!["http:", "https:"].includes(url.protocol) || !url.hostname || url.username || url.password) return null;
  return url.href;
}

/** A text in pieces: words, and the addresses that stand in it. The full stop after one is not part of it. */
export function webParts(text: string): (string | { href: string; shown: string })[] {
  const parts: ReturnType<typeof webParts> = [];
  let from = 0;
  for (const m of text.matchAll(/\bhttps?:\/\/[^\s<>"'`|\\^{}]+/gi)) {
    let shown = m[0].replace(/[.,;:!?*_]+$/, "");
    // "(see https://a.example/b)", but "https://a.example/b_(c)" is whole.
    while (/[)\]]$/.test(shown) && !balanced(shown)) shown = shown.slice(0, -1).replace(/[.,;:!?*_]+$/, "");
    const href = webAddress(shown);
    if (!href) continue;
    if (m.index > from) parts.push(text.slice(from, m.index));
    parts.push({ href, shown });
    from = m.index + shown.length;
  }
  if (from < text.length) parts.push(text.slice(from));
  return parts;
}

const count = (text: string, ch: string) => text.split(ch).length - 1;
const balanced = (text: string) => count(text, "(") >= count(text, ")") && count(text, "[") >= count(text, "]");
