<script lang="ts">
  // Renders a git patch with @pierre/diffs (Apache-2.0): syntax colors, unified or split,
  // collapsed unchanged lines. The library loads the first time a diff opens, so it costs
  // nothing at start. If it cannot load, the patch shows as plain colored lines.
  import { onDestroy, tick } from "svelte";
  import type { FileDiff as PierreFileDiff, FileDiffMetadata } from "@pierre/diffs";
  import { lang, t } from "../i18n";
  import { canHighlight } from "./langs";
  import { scrollable } from "../ui/scrollable";
  import Spinner from "../ui/Spinner.svelte";

  let {
    patch,
    diffStyle = "unified",
    wrap = false,
    focusFile = null,
    onFocused,
  }: {
    patch: string;
    diffStyle?: "unified" | "split";
    wrap?: boolean;
    focusFile?: string | null;
    onFocused?: () => void;
  } = $props();

  type Lib = typeof import("@pierre/diffs");

  let host: HTMLDivElement | undefined = $state();
  let failed: string | null = $state(null);
  let loading = $state(true);
  let files: FileDiffMetadata[] = $state([]);
  let views: PierreFileDiff[] = [];
  let lib: Lib | null = null;
  let renderToken = 0;

  // Mandor's colors and fonts inside the diff (the library draws in a shadow root; our
  // CSS variables still reach it). Every color of the code must keep 4.5:1 on the grounds of
  // changed lines and words; a test checks it.
  const CSS = `:host{
    --diffs-dark-bg: var(--panel);
    --diffs-font-family: var(--mono);
    --diffs-header-font-family: var(--sans);
    --diffs-font-size: 12px;
    --diffs-line-height: 19px;
    --diffs-tab-size: 4;
    --diffs-addition-color-override: var(--ok);
    --diffs-deletion-color-override: var(--bad);
    --diffs-bg-addition-override: color-mix(in srgb, var(--ok) 11%, var(--panel));
    --diffs-bg-deletion-override: color-mix(in srgb, var(--bad) 11%, var(--panel));
    --diffs-bg-addition-emphasis-override: color-mix(in srgb, var(--ok) 11%, transparent);
    --diffs-bg-deletion-emphasis-override: color-mix(in srgb, var(--bad) 11%, transparent);
    --diffs-fg-number-override: var(--muted);
    --diffs-bg-separator-override: var(--panel-2);
  }`;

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
    for (const v of views) v.cleanUp();
    views = [];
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
      const m = (lib ??= await loadLib());
      if (token !== renderToken) return;
      setTexts(m);
      const parsed = text.trim() ? m.parsePatchFiles(text) : [];
      files = parsed.flatMap((p) => p.files).map((f) => withLanguage(m, f));
      await tick();
      if (token !== renderToken || !host) return;
      cleanUp();
      const slots = host.querySelectorAll<HTMLElement>("[data-slot]");
      files.forEach((f, i) => {
        const slot = slots[i];
        if (!slot) return;
        const view = new m.FileDiff({
          theme: { dark: "pierre-dark", light: "pierre-light" },
          themeType: "dark",
          diffStyle: style,
          overflow: wrapLines ? "wrap" : "scroll",
          diffIndicators: "bars",
          hunkSeparators: "line-info",
          unsafeCSS: CSS,
        });
        view.render({ fileDiff: f, containerWrapper: slot });
        views.push(view);
      });
    } catch (e) {
      if (token === renderToken) failed = e instanceof Error ? e.message : String(e);
    } finally {
      if (token === renderToken) loading = false;
    }
  }

  $effect(() => {
    // The language too: the viewer draws its texts when it renders.
    void lang();
    void render(patch, diffStyle, wrap);
  });

  // Scroll to the file picked on the card, once it is drawn.
  $effect(() => {
    const target = focusFile;
    if (!target || loading || !host) return;
    const i = files.findIndex((f) => f.name === target || f.prevName === target);
    const slot = host.querySelectorAll<HTMLElement>("[data-slot]")[i];
    if (slot) slot.scrollIntoView({ block: "start" });
    onFocused?.();
  });

  onDestroy(() => {
    renderToken++;
    cleanUp();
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
  <pre class="plain mono" {@attach scrollable(t("Diff", "Diff"))}>{#each patch.split("\n") as l, i (i)}<span class={lineClass(l)}>{l}
</span>{/each}</pre>
{:else}
  {#if loading}<div class="muted note"><Spinner />{t("Loading the diff…", "Memuat diff…")}</div>{/if}
  <div class="files" bind:this={host}>
    {#each files as f, i (`${i}:${f.name}`)}
      <div class="slot" data-slot data-path={f.name}></div>
    {/each}
  </div>
{/if}

<style>
  .files { display: flex; flex-direction: column; gap: 12px; }
  .slot {
    border: 1px solid var(--line);
    border-radius: var(--radius);
    overflow: hidden;
    scroll-margin-top: 8px;
  }
  .note { font-size: var(--text-sm); padding: 4px 0 8px; }
  .plain { margin: 0; font-size: 12px; line-height: 1.45; overflow: auto; }
  .plain span { display: block; white-space: pre; }
  .add { color: var(--ok); }
  .del { color: var(--bad); }
  .hunk { color: var(--muted); }
  .head { color: var(--text); font-weight: 600; margin-top: 8px; }
</style>
