// The search in the text of answers, for Ctrl+K.
import { api, errorText } from "./api";
import { plainLine } from "./palette";
import { store } from "./store.svelte";

/** Shorter words are in nearly every answer. */
const MIN = 3;
const WAIT = 250;

export class AnswerSearch {
  /** The line found per task, for the query `q` (lowercased, trimmed). */
  private hits: { q: string; lines: Record<string, string> } = $state({ q: "", lines: {} });
  private turn = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;

  /** Asks a moment after the last key; only the answer to the newest question counts. */
  ask(typed: string) {
    clearTimeout(this.timer);
    const text = typed.trim();
    const q = text.toLowerCase();
    const turn = ++this.turn;
    if (q.length < MIN || q === this.hits.q) return;
    this.timer = setTimeout(() => {
      const ids = Object.values(store.allEntries).flat().map((e) => e.task_id);
      if (ids.length === 0) {
        if (turn === this.turn) this.hits = { q, lines: {} };
        return;
      }
      api.searchAnswers(ids, text).then(
        (list) => {
          if (turn === this.turn) this.hits = { q, lines: Object.fromEntries(list.map((h) => [h.task_id, plainLine(h.line)])) };
        },
        (e) => {
          if (turn !== this.turn) return;
          this.hits = { q, lines: {} };
          store.error = errorText(e);
        },
      );
    }, WAIT);
  }
  stop() {
    this.turn++;
    clearTimeout(this.timer);
  }

  /** The line of a task's answer that holds the query, once it was found. */
  line(typed: string, taskId: string): string | undefined {
    return this.hits.q && this.hits.q === typed.trim().toLowerCase() ? this.hits.lines[taskId] : undefined;
  }
  /** Still searching for this query. */
  pending(typed: string): boolean {
    const q = typed.trim().toLowerCase();
    return q.length >= MIN && this.hits.q !== q;
  }
}
