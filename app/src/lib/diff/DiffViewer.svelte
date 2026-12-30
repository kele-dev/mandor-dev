<script module lang="ts">
  import type { WorkerPoolManager } from "@pierre/diffs/worker";

  // The colors come from a thread of their own: the words stand at once, and the window goes on while a grammar
  // is read, which took more than a second for the first TypeScript file. One pool serves every diff.
  let pool: Promise<WorkerPoolManager> | null = null;
  const loadPool = () =>
    (pool ??= Promise.all([import("@pierre/diffs/worker"), import("./worker?worker")]).then(
      ([m, w]) =>
        new m.WorkerPoolManager(
          { workerFactory: () => new w.default(), poolSize: 2 },
          { theme: { dark: "pierre-dark", light: "pierre-light" } },
        ),
    ));
</script>

<script lang="ts">
  // Renders a git patch with @pierre/diffs (Apache-2.0): syntax colors, unified or split,
  // collapsed unchanged lines. The library loads the first time a diff opens, so it costs
  // nothing at start. If it cannot load, the patch shows as plain colored lines. Of a large diff only the
  // part in sight is drawn, with the library's own virtual mode.
  import { mount, onDestroy, tick, unmount, untrack } from "svelte";
  import type { DiffLineAnnotation, FileDiff as PierreFileDiff, FileDiffMetadata, FileDiffOptions, SelectedLineRange } from "@pierre/diffs";
  import type { DiffComment } from "../comments";
  import { lang, t } from "../i18n";
  import { canHighlight } from "./langs";
  import { store } from "../store.svelte";
  import FileMark from "./FileMark.svelte";
  import LineComment from "./LineComment.svelte";
  import { isLockfile } from "./lockfiles";
  import { readingOrder } from "./order";
  import { printOf } from "./seen";
  import Checkbox from "../ui/Checkbox.svelte";
  import Scroll from "../ui/Scroll.svelte";
  import Spinner from "../ui/Spinner.svelte";

  let {
    patch,
    diffStyle = "unified",
    wrap = false,
    focusFile = null,
    onFocused,
    taskId,
    comments = [],
    onComment,
    picked,
    onpick,
    scroller = null,
  }: {
    patch: string;
    diffStyle?: "unified" | "split";
    wrap?: boolean;
    focusFile?: string | null;
    onFocused?: () => void;
    taskId: string;
    comments?: DiffComment[];
    /** With it, a line under the pointer has a button to comment on it, or on the lines it is dragged over. */
    onComment?: (at: Omit<DiffComment, "id" | "text">) => void;
    /** While files are picked for an apply: the picked ones. */
    picked?: string[];
    onpick?: (path: string, on: boolean) => void;
    /** What the diff scrolls in: without it all of a large diff is drawn. */
    scroller?: HTMLElement | null;
  } = $props();

  /** From this many characters on only what is in sight is drawn: that costs a little for each scroll. */
  const LARGE = 60_000;

  type Lib = typeof import("@pierre/diffs");

  let host: HTMLDivElement | undefined = $state();
  let failed: string | null = $state(null);
  let loading = $state(true);
  /** The first files stand there already. */
  let started = $state(false);
  // Raw: a proxy cannot go to the thread that colors.
  let files: FileDiffMetadata[] = $state.raw([]);
  let views: PierreFileDiff<string>[] = [];
  let window_: InstanceType<Lib["Virtualizer"]> | null = null;
  let lib: Lib | null = null;
  let renderToken = 0;

  // Mandor's colors and fonts inside the diff (the library draws in a shadow root; our
  // CSS variables still reach it). Every color of the code must keep 4.5:1 on the grounds of
  // changed lines and words; a test checks it.
  const CSS = `:host{
    --diffs-dark-bg: var(--ground);
    --diffs-font-family: var(--mono);
    --diffs-header-font-family: var(--sans);
    --diffs-font-size: 12px;
    --diffs-line-height: 19px;
    --diffs-tab-size: 4;
    --diffs-addition-color-override: var(--ok);
    --diffs-deletion-color-override: var(--bad);
    --diffs-bg-addition-override: color-mix(in srgb, var(--ok) 9%, var(--ground));
    --diffs-bg-deletion-override: color-mix(in srgb, var(--bad) 9%, var(--ground));
    --diffs-bg-addition-emphasis-override: color-mix(in srgb, var(--ok) 9%, transparent);
    --diffs-bg-deletion-emphasis-override: color-mix(in srgb, var(--bad) 9%, transparent);
    --diffs-fg-number-override: var(--muted);
    --diffs-bg-separator-override: transparent;
  }
  /* What did not change is the quietest line, and the numbers stand as on the card: added, then removed. */
  [data-separator]{color:var(--muted);opacity:.7}
  [data-metadata]{display:flex}
  [data-deletions-count]{order:1}
  [data-metadata] slot{display:flex;order:2}
  [data-utility-button]{background-color:var(--accent);color:var(--on-accent)}
  `;

  // The viewer asks for the element of a comment each time it draws: it gets the same one, with what is typed in it.
  const drawn = new Map<string, { el: HTMLElement; made: ReturnType<typeof mount> }>();
  function commentEl(id: string): HTMLElement {
    let found = drawn.get(id);
    if (!found) {
      const el = document.createElement("div");
      drawn.set(id, (found = { el, made: mount(LineComment, { target: el, props: { taskId, id } }) }));
    }
    return found.el;
  }
  function dropComments(keep: (id: string) => boolean) {
    for (const [id, { made }] of drawn) {
      if (keep(id)) continue;
      void unmount(made);
      drawn.delete(id);
    }
  }
  // The same for what stands beside a file's name.
  let heads: { el: HTMLElement; made: ReturnType<typeof mount> }[] = [];
  let prints: string[] = [];
  function headOf(path: string, print: string): HTMLElement {
    const el = document.createElement("div");
    heads.push({ el, made: mount(FileMark, { target: el, props: { taskId, path, print } }) });
    return el;
  }

  /** Looked at, or a lock file nobody asked for and nobody wrote a comment in. */
  const folded = (path: string, print: string) =>
    store.hasSeen(path, print) || (isLockfile(path) && !store.unfolded[`${taskId}:${path}`] && !comments.some((c) => c.file === path));

  /** The comments of a file as the viewer takes them: under their last line. */
  const marks = (file: string): DiffLineAnnotation<string>[] =>
    comments.filter((c) => c.file === file).map((c) => ({ side: c.side, lineNumber: c.to, metadata: c.id }));

  function commentOn(file: string, range: SelectedLineRange) {
    const side = range.endSide ?? range.side ?? "additions";
    // A range over both sides counts from one line only: the numbers of two files do not compare.
    const start = (range.side ?? side) === side ? range.start : range.end;
    onComment?.({ file, side, from: Math.min(start, range.end), to: Math.max(start, range.end) });
  }

  let loader: Promise<Lib> | null = null;
  const loadLib = (): Promise<Lib> => (loader ??= import("@pierre/diffs"));

  /** The viewer's own texts, in the chosen language. */
  function setTexts(m: Lib) {
    m.i18n.set({
      locale: lang(),
      messages: {
        unmodifiedLines: t(
          "{count, plural, one {# unchanged line} other {# unchanged lines}}",
          "{count, plural, other {# baris tidak berubah}}",
        ),
        unknownUnmodifiedLines: t("There may be more unchanged lines", "Mungkin ada baris lain yang tidak berubah"),
        loadingUnchangedLines: t("Loading lines…", "Memuat baris…"),
        failedToLoadUnchangedLines: t("Could not load the lines", "Gagal memuat baris"),
        expandAll: t("Expand all", "Buka semua"),
        expandLine: t("Show the whole line", "Tampilkan baris penuh"),
        noNewlineAtEndOfFile: t("No newline at the end of the file", "Tidak ada baris baru di akhir file"),
      },
    });
  }

  function cleanUp() {
    started = false;
    for (const v of views) v.cleanUp();
    views = [];
    window_?.cleanUp();
    window_ = null;
    for (const h of heads) void unmount(h.made);
    heads = [];
  }

  /** The file's language, or plain text for languages the viewer does not ship. */
  function withLanguage(m: Lib, f: FileDiffMetadata): FileDiffMetadata {
    const lang = f.lang ?? m.getFiletypeFromFileName(f.name);
    return lang === "text" || lang === "ansi" || canHighlight(lang) ? f : m.setLanguageOverride(f, "text");
  }

  async function render(text: string, style: "unified" | "split", wrapLines: boolean) {
    const token = ++renderToken;
    loading = true;
    failed = null;
    try {
      // Without the thread the library colors by itself.
      const [m, colors] = await Promise.all([loadLib(), loadPool().catch(() => undefined)]);
      lib = m;
      if (token !== renderToken) return;
      setTexts(m);
      const parsed = text.trim() ? m.parsePatchFiles(text) : [];
      const order = untrack(() => readingOrder(store.writeOf(taskId)?.files ?? []));
      const place = (f: FileDiffMetadata) => order.get(f.name) ?? order.size;
      files = parsed.flatMap((p) => p.files).sort((a, b) => place(a) - place(b)).map((f) => withLanguage(m, f));
      await tick();
      if (token !== renderToken || !host) return;
      cleanUp();
      prints = files.map(printOf);
      if (scroller && text.length > LARGE) {
        // Files further away get their colors when one comes near them, not all in the first moment.
        window_ = new m.Virtualizer({ overscrollSize: 400, intersectionObserverMargin: 400 });
        window_.setup(scroller);
      }
      const slots = host.querySelectorAll<HTMLElement>("[data-slot]");
      let since = performance.now();
      for (const [i, f] of files.entries()) {
        const slot = slots[i];
        if (!slot) continue;
        // Many files take a while: the window goes on in between.
        if (performance.now() - since > 12) {
          await new Promise(requestAnimationFrame);
          if (token !== renderToken) return;
          since = performance.now();
        }
        const head = headOf(f.name, prints[i]!);
        const options: FileDiffOptions<string, undefined> = {
          theme: { dark: "pierre-dark", light: "pierre-light" },
          themeType: "dark",
          diffStyle: style,
          overflow: wrapLines ? "wrap" : "scroll",
          diffIndicators: "bars",
          hunkSeparators: "line-info",
          unsafeCSS: CSS,
          enableGutterUtility: !!onComment,
          enableLineSelection: !!onComment,
          onGutterUtilityClick: (range) => {
            view.setSelectedLines(null);
            commentOn(f.name, range);
          },
          renderAnnotation: (a) => (a.metadata ? commentEl(a.metadata) : undefined),
          renderHeaderMetadata: () => head,
          collapsed: untrack(() => folded(f.name, prints[i]!)),
        };
        const view: PierreFileDiff<string> = window_ ? new m.VirtualizedFileDiff<string>(options, window_, undefined, colors) : new m.FileDiff<string>(options, colors);
        view.render({ fileDiff: f, containerWrapper: slot, lineAnnotations: marks(f.name) });
        views.push(view);
        started = true;
      }
    } catch (e) {
      if (token === renderToken) failed = e instanceof Error ? e.message : String(e);
    } finally {
      if (token === renderToken) loading = false;
    }
  }

  $effect(() => {
    // The language too: the viewer draws its texts when it renders.
    void lang();
    void !!onComment;
    void render(patch, diffStyle, wrap);
  });

  // A comment more or less: only the files are drawn again, not the patch read.
  const places = $derived(comments.map((c) => `${c.id}:${c.file}:${c.side}:${c.to}`).join("\n"));
  $effect(() => {
    void places;
    untrack(() => {
      dropComments((id) => comments.some((c) => c.id === id));
      if (loading) return;
      views.forEach((view, i) => {
        const f = files[i];
        if (!f) return;
        view.setLineAnnotations(marks(f.name));
        view.rerender();
      });
    });
  });

  // A file that was looked at is folded, as is one of a package manager, and opens again without the mark.
  $effect(() => {
    if (loading) return;
    views.forEach((view, i) => {
      const f = files[i];
      if (!f) return;
      const collapsed = folded(f.name, prints[i]!);
      if (!!view.options.collapsed === collapsed) return;
      view.setOptions({ ...view.options, collapsed });
      view.rerender();
    });
  });

  // Scroll to the file picked on the card, once it is drawn.
  $effect(() => {
    const target = focusFile;
    if (!target || loading || !host) return;
    // Asked for by name: it opens.
    if (isLockfile(target)) store.unfolded[`${taskId}:${target}`] = true;
    const i = files.findIndex((f) => f.name === target || f.prevName === target);
    const slot = host.querySelectorAll<HTMLElement>("[data-slot]")[i];
    if (slot) slot.scrollIntoView({ block: "start" });
    onFocused?.();
  });

  onDestroy(() => {
    renderToken++;
    cleanUp();
    dropComments(() => false);
  });

  function lineClass(l: string): string {
    if (l.startsWith("+") && !l.startsWith("+++")) return "add";
    if (l.startsWith("-") && !l.startsWith("---")) return "del";
    if (l.startsWith("@@")) return "hunk";
    if (l.startsWith("diff --git")) return "head";
    return "";
  }
</script>

{#if failed}
  <div class="muted note">{t("The diff viewer could not load", "Penampil diff tidak bisa dimuat")} ({failed}). {t("Here is the diff without syntax colors.", "Ini diff-nya tanpa warna sintaks.")}</div>
  <Scroll axis="both" label={t("Diff", "Diff")}><pre class="plain mono">{#each patch.split("\n") as l, i (i)}<span class={lineClass(l)}>{l}
</span>{/each}</pre></Scroll>
{:else}
  {#if loading && !started}<div class="muted note"><Spinner />{t("Loading the diff…", "Memuat diff…")}</div>{/if}
  <div class="files" bind:this={host}>
    {#each files as f, i (`${i}:${f.name}`)}
      <div class="file">
        {#if picked}
          <div class="pick"><Checkbox checked={picked.includes(f.name)} onchange={(on) => onpick?.(f.name, on)}>{t("Apply this file", "Terapkan file ini")}</Checkbox></div>
        {/if}
        <div class="slot" data-slot data-path={f.name} data-file={f.name}></div>
      </div>
    {/each}
  </div>
{/if}

<style>
  .files { display: flex; flex-direction: column; gap: 12px; }
  .pick { padding: 0 0 6px 6px; font-size: var(--text-sm); animation: list-in 150ms ease-out; }
  .slot {
    border-radius: var(--radius);
    overflow: hidden;
    scroll-margin-top: 8px;
  }
  .note { font-size: var(--text-sm); padding: 4px 0 8px; }
  .plain { margin: 0; font-size: 12px; line-height: 1.45; }
  .plain span { display: block; white-space: pre; }
  .add { color: var(--ok); }
  .del { color: var(--bad); }
  .hunk { color: var(--muted); }
  .head { color: var(--text); font-weight: 600; margin-top: 8px; }
</style>
