<script lang="ts">
  // Ctrl+F: finds words in what you wrote and in the answers of this folder, the newest task first, also in
  // tasks that are folded. Enter goes on to the next place.
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { AnswerSearch } from "./answers.svelte";
  import { FIND_MIN, holds, places } from "./find";
  import { t } from "./i18n";
  import { store, type Entry } from "./store.svelte";
  import IconButton from "./ui/IconButton.svelte";
  import Input from "./ui/Input.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { entries, show, onclose }: {
    entries: Entry[];
    /** Puts the task in the page, unfolded. */
    show: (id: string) => Promise<HTMLElement | null>;
    onclose: () => void;
  } = $props();

  const ALL = "found";
  const NOW = "found-now";
  let field: HTMLInputElement | null = $state(null);
  let typed = $state("");
  /** The task among the found ones, and the place in it. */
  let at = $state(0);
  let spots: Range[] = [];
  let spot = 0;
  let turn = 0;

  const answers = new AnswerSearch();
  $effect(() => {
    const text = typed;
    untrack(() => answers.ask(text));
    return () => answers.stop();
  });
  const found = $derived(
    typed.trim().length < FIND_MIN
      ? []
      : [...entries].reverse().filter((e) => holds(e.goal, typed) || answers.line(typed, e.task_id) !== undefined).map((e) => e.task_id),
  );
  const key = $derived(found.join());
  const pending = $derived(answers.pending(typed));

  // The words or what they are found in changed: begin with the newest again.
  $effect(() => {
    void key;
    void typed;
    untrack(() => {
      at = 0;
      void open("first");
    });
  });

  /** All places of the words in what the page shows of a task. */
  function look(task: HTMLElement): Range[] {
    const out: Range[] = [];
    for (const part of task.querySelectorAll(".bubble, .final")) {
      const walk = document.createTreeWalker(part, NodeFilter.SHOW_TEXT);
      for (let node = walk.nextNode(); node; node = walk.nextNode()) {
        for (const p of places(node.nodeValue ?? "", typed)) {
          const range = new Range();
          range.setStart(node, p.from);
          range.setEnd(node, p.to);
          out.push(range);
        }
      }
    }
    return out;
  }

  function mark() {
    CSS.highlights?.delete(ALL);
    CSS.highlights?.delete(NOW);
    if (!spots.length || !CSS.highlights) return;
    CSS.highlights.set(ALL, new Highlight(...spots));
    const now = new Highlight(spots[spot]!);
    now.priority = 1;
    CSS.highlights.set(NOW, now);
  }

  async function open(where: "first" | "last") {
    const mine = ++turn;
    const id = found[at];
    store.finding = id ? { id, words: typed } : null;
    spots = [];
    mark();
    if (!id) return;
    const task = await show(id);
    if (mine !== turn || !task) return;
    // It may still unfold: its places are known when it stands.
    const folds = [task.closest(".ui-fold-content"), ...task.querySelectorAll(".bubble .ui-fold-content")];
    await Promise.all(folds.flatMap((f) => f?.getAnimations() ?? []).map((a) => a.finished.catch(() => {})));
    if (mine !== turn) return;
    spots = look(task);
    spot = where === "first" ? 0 : Math.max(0, spots.length - 1);
    mark();
    if (spots.length) reveal();
    else task.scrollIntoView({ block: "start" });
  }
  function reveal() {
    const now = spots[spot];
    const around = now?.startContainer.parentElement;
    if (!now || !around) return;
    around.scrollIntoView({ block: "center" });
    // The words can be one line of a very long text: that line comes to the middle, not the text.
    const view = around.closest(".transcript")?.closest(".ui-scroll-view");
    if (!view) return;
    const line = now.getBoundingClientRect();
    const frame = view.getBoundingClientRect();
    view.scrollTop += line.top + line.height / 2 - (frame.top + frame.height / 2);
  }

  function go(step: 1 | -1) {
    if (!found.length) return;
    if (spots[spot + step]) {
      spot += step;
      mark();
      reveal();
      return;
    }
    at = (at + step + found.length) % found.length;
    void open(step === 1 ? "first" : "last");
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (e.key === "Enter" || e.key === "F3") go(e.shiftKey ? -1 : 1);
    else if (e.key === "Escape") onclose();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  /** Ctrl+F again: the words are chosen, to type others. */
  export function again() {
    field?.focus();
    field?.select();
  }
  onMount(() => void tick().then(again));
  onDestroy(() => {
    turn++;
    store.finding = null;
    CSS.highlights?.delete(ALL);
    CSS.highlights?.delete(NOW);
  });
</script>

<div class="find" role="search">
  <Input
    bind:ref={field}
    aria-label={t("Find in this conversation", "Cari di percakapan ini")}
    placeholder={t("Find in this conversation", "Cari di percakapan ini")}
    autocomplete="off"
    spellcheck={false}
    bind:value={typed}
    {onkeydown}
  />
  <span class="count" role="status">
    {#if found.length}{t(`Task ${at + 1} of ${found.length}`, `Tugas ${at + 1} dari ${found.length}`)}{:else if pending}<Spinner />{:else if typed.trim().length >= FIND_MIN}{t("Not found", "Tidak ada")}{/if}
  </span>
  <IconButton icon="up" size={14} disabled={!found.length} label={t("Previous (Shift+Enter)", "Sebelumnya (Shift+Enter)")} onclick={() => go(-1)} />
  <IconButton icon="down" size={14} disabled={!found.length} label={t("Next (Enter)", "Berikutnya (Enter)")} onclick={() => go(1)} />
  <IconButton icon="close" size={14} label={t("Close (Esc)", "Tutup (Esc)")} onclick={onclose} />
</div>

<style>
  .find { position: absolute; z-index: 2; top: 8px; right: 16px; display: flex; align-items: center; gap: 2px; width: min(400px, calc(100% - 32px)); padding: 4px; border-radius: var(--radius); background: var(--panel); box-shadow: var(--shadow-popover); animation: list-in-up 150ms ease-out; }
  .find :global(input) { flex: 1; min-width: 0; border-color: transparent; background: transparent; }
  .count { flex: none; margin: 0 6px; color: var(--muted); font-size: var(--text-xs); font-variant-numeric: tabular-nums; }
  :global(::highlight(found)) { background-color: var(--line-input); }
  :global(::highlight(found-now)) { background-color: var(--accent); color: var(--on-accent); }
</style>
