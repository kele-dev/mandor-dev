// Pieces of an agent's answer that go back to an agent. Pure functions: tests/quote.test.mjs.
import type { Block } from "./markdown.ts";

/** The most of a selection that goes along: the rest is in the answer, which the agent gets too. */
const LETTERS = 600;

/** The words of a selection as a quote; empty when there are none. */
export function quoted(selection: string): string {
  const lines = selection.replace(/\r/g, "").split("\n").map((l) => l.trim()).filter(Boolean);
  let text = lines.join("\n");
  if (!/[\p{L}\p{N}]/u.test(text)) return "";
  if (text.length > LETTERS) text = `${text.slice(0, LETTERS).trimEnd()}…`;
  return text.split("\n").map((l) => `> ${l}`).join("\n");
}

/** The message with a quote at its end and room to write below it. */
export function withQuote(message: string, quote: string): string {
  const before = message.trimEnd();
  return `${before}${before ? "\n\n" : ""}${quote}\n\n`;
}

/** The numbered points of an answer, by the line where each stands: what a reviewer found. */
export function findings(blocks: Block[]): number[] {
  return blocks.flatMap((b) => (b.type === "list" && b.ordered ? b.items.map((i) => i.line) : []));
}

/**
 * The words of the point that begins at `line`: to the next one, a heading, or a paragraph that does not
 * belong to it any more.
 */
export function pointAt(answer: string, line: number): string {
  const lines = answer.replace(/\r\n?/g, "\n").split("\n");
  const first = lines[line] ?? "";
  const kept = [first.trim().replace(/^\d+[.)]\s+/, "")];
  let gap = false;
  for (const next of lines.slice(line + 1)) {
    if (!next.trim()) {
      gap = true;
      continue;
    }
    if (/^\s{0,1}(\d+[.)]\s|#{1,6}\s|(-{3,}|\*{3,}|_{3,})\s*$)/.test(next) || (gap && !/^\s{2,}/.test(next))) break;
    if (gap) kept.push("");
    gap = false;
    kept.push(next.trim());
  }
  // The message box shows the text as it is, so the stars would only be in the way.
  return kept.join("\n").replaceAll("**", "");
}

/** What the agent that writes is asked to do with the picked points. */
export function fixPoints(intro: string, points: string[]): string {
  const list = points.map((p, i) => `${i + 1}. ${p.replace(/\n(?=.)/g, "\n   ")}`);
  return `${intro}\n\n${list.join("\n")}`;
}
